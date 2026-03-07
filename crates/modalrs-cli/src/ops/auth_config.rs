use anyhow::{Context, Result, anyhow};
use modal_rs::auth::{TokenFlowCreateOptions, TokenInfoIdentity};
use modal_rs::config::{
    ModalProfile, activate_profile, get_active_profile_name, set_default_environment,
};
use modal_rs::{ModalClient, WorkspaceLookupInfo};
use serde::Serialize;

use crate::context::{config_path, list_all_profiles, load_config, write_profile};

#[derive(Debug, Clone, Serialize)]
pub struct ProfileStatus {
    pub name: String,
    pub active: bool,
    pub workspace: String,
    pub environment: Option<String>,
    pub server_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TokenInfoView {
    pub token_id: String,
    pub workspace_id: String,
    pub workspace_name: Option<String>,
    pub identity_kind: Option<String>,
    pub identity_name: Option<String>,
    pub created_at: Option<String>,
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TokenWriteResult {
    pub profile: String,
    pub workspace: Option<String>,
    pub config_path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TokenFlowStart {
    pub web_url: String,
    pub code: String,
}

pub fn profile_current() -> Result<String> {
    Ok(get_active_profile_name()?)
}

pub fn profile_activate(name: &str) -> Result<()> {
    Ok(activate_profile(name)?)
}

pub async fn profile_list() -> Result<Vec<ProfileStatus>> {
    let profiles = list_all_profiles()?;
    let active = profile_current().unwrap_or_default();
    let mut rows = Vec::with_capacity(profiles.len());

    for (name, profile) in profiles {
        let workspace = match lookup_workspace_for_profile(&name, &profile).await {
            Ok(info) => info
                .username
                .or(info.workspace_name)
                .unwrap_or_else(|| "Unknown".to_string()),
            Err(err) => format!("Unknown ({err})"),
        };
        rows.push(ProfileStatus {
            name: name.clone(),
            active: name == active,
            workspace,
            environment: profile.environment.clone(),
            server_url: profile.server_url.clone(),
        });
    }

    Ok(rows)
}

pub fn config_show(profile_override: Option<&str>, redact: bool) -> Result<serde_json::Value> {
    let config = load_config(profile_override)?;
    let token_secret = if redact {
        "***".to_string()
    } else {
        config.token_secret
    };
    Ok(serde_json::json!({
        "profile": config.profile,
        "server_url": config.server_url,
        "token_id": config.token_id,
        "token_secret": token_secret,
        "environment": config.environment,
        "image_builder_version": config.image_builder_version,
        "loglevel": config.loglevel,
        "task_command_router_insecure": config.task_command_router_insecure,
    }))
}

pub fn config_set_environment(name: &str) -> Result<()> {
    Ok(set_default_environment(name)?)
}

pub async fn token_info(profile_override: Option<&str>) -> Result<TokenInfoView> {
    let config = load_config(profile_override)?;
    let mut client = ModalClient::from_config(config).await?;
    let info = client.auth().token_info().await?;
    let (identity_kind, identity_name) = match info.identity {
        Some(TokenInfoIdentity::User(user)) => (Some("user".to_string()), Some(user.username)),
        Some(TokenInfoIdentity::ServiceUser(service)) => (
            Some("service-user".to_string()),
            Some(service.service_user_name),
        ),
        None => (None, None),
    };

    Ok(TokenInfoView {
        token_id: info.token_id,
        workspace_id: info.workspace_id,
        workspace_name: info.workspace_name,
        identity_kind,
        identity_name,
        created_at: info.created_at.map(format_timestamp),
        expires_at: info.expires_at.map(format_timestamp),
    })
}

pub async fn token_set(
    token_id: &str,
    token_secret: &str,
    profile_override: Option<&str>,
    activate: bool,
    verify: bool,
) -> Result<TokenWriteResult> {
    let (profile_name, workspace) =
        determine_profile_name(profile_override, token_id, token_secret, verify).await?;
    let profile = ModalProfile {
        token_id: Some(token_id.to_string()),
        token_secret: Some(token_secret.to_string()),
        active: Some(activate),
        ..Default::default()
    };
    write_profile(&profile_name, &profile, activate, true)?;
    Ok(TokenWriteResult {
        profile: profile_name,
        workspace,
        config_path: config_path()?.display().to_string(),
    })
}

pub async fn token_flow_start() -> Result<TokenFlowStart> {
    let config = load_config(None)?;
    let mut client = ModalClient::from_config(config).await?;
    let flow = client
        .auth()
        .create_token_flow(TokenFlowCreateOptions::default())
        .await?;
    Ok(TokenFlowStart {
        web_url: flow.web_url,
        code: flow.code,
    })
}

pub async fn token_new(
    profile_override: Option<&str>,
    activate: bool,
    verify: bool,
    source: Option<&str>,
) -> Result<(TokenFlowStart, TokenWriteResult)> {
    let config = load_config(profile_override)?;
    let mut client = ModalClient::from_config(config).await?;
    let mut options = TokenFlowCreateOptions::default();
    if let Some(source) = source {
        options = options.with_utm_source(source.to_string());
    }
    let flow = client.auth().create_token_flow(options).await?;
    let start = TokenFlowStart {
        web_url: flow.web_url.clone(),
        code: flow.code.clone(),
    };
    let wait_result = client
        .auth()
        .wait_token_flow(&flow, 300.0)
        .await
        .context("token flow did not complete successfully")?;
    let credentials = wait_result
        .credentials
        .ok_or_else(|| anyhow!("token flow timed out before credentials were issued"))?;

    let result = token_set(
        &credentials.token_id,
        &credentials.token_secret,
        profile_override.or(wait_result.workspace_username.as_deref()),
        activate,
        verify,
    )
    .await?;

    Ok((start, result))
}

async fn determine_profile_name(
    profile_override: Option<&str>,
    token_id: &str,
    token_secret: &str,
    verify: bool,
) -> Result<(String, Option<String>)> {
    if let Some(profile) = profile_override {
        let workspace = if verify {
            Some(lookup_workspace(token_id, token_secret).await?)
        } else {
            None
        };
        return Ok((profile.to_string(), workspace));
    }

    let workspace = lookup_workspace(token_id, token_secret).await?;
    Ok((workspace.clone(), Some(workspace)))
}

async fn lookup_workspace(token_id: &str, token_secret: &str) -> Result<String> {
    let mut client = ModalClient::connect_with_credentials(token_id, token_secret).await?;
    let info = client.workspace().lookup().await?;
    info.username
        .or(info.workspace_name)
        .ok_or_else(|| anyhow!("workspace lookup returned no name"))
}

async fn lookup_workspace_for_profile(
    name: &str,
    profile: &ModalProfile,
) -> Result<WorkspaceLookupInfo> {
    let config = modal_rs::config::ModalConfig {
        profile: name.to_string(),
        server_url: profile
            .server_url
            .clone()
            .unwrap_or_else(|| "https://api.modal.com".to_string()),
        token_id: profile
            .token_id
            .clone()
            .ok_or_else(|| anyhow!("authentication failure"))?,
        token_secret: profile
            .token_secret
            .clone()
            .ok_or_else(|| anyhow!("authentication failure"))?,
        environment: profile.environment.clone(),
        image_builder_version: profile.image_builder_version.clone(),
        loglevel: profile.loglevel.clone(),
        task_command_router_insecure: profile.task_command_router_insecure.unwrap_or(false),
    };
    let mut client = ModalClient::from_config(config).await?;
    Ok(client.workspace().lookup().await?)
}

fn format_timestamp(timestamp: prost_types::Timestamp) -> String {
    format!("{}.{}", timestamp.seconds, timestamp.nanos)
}
