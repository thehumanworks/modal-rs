use anyhow::{Context, Result, anyhow};
use modal_rs::ModalClient;
use modal_rs::config::{
    ModalConfig, ModalProfile, get_config_path, list_profiles, read_modal_config,
};
use serde::Serialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum ColorMode {
    Auto,
    Always,
    Never,
}

#[derive(Debug, Clone, Serialize)]
pub struct RuntimeContext {
    pub profile: String,
    pub environment: String,
}

pub async fn connect(
    profile_override: Option<&str>,
    environment_override: Option<&str>,
) -> Result<(ModalClient, RuntimeContext)> {
    let config = load_config(profile_override)?;
    let environment = environment_override
        .map(ToOwned::to_owned)
        .or_else(|| config.environment.clone())
        .unwrap_or_else(|| "main".to_string());
    let profile = config.profile.clone();
    let client = ModalClient::from_config(config).await?;
    Ok((
        client,
        RuntimeContext {
            profile,
            environment,
        },
    ))
}

pub fn load_config(profile_override: Option<&str>) -> Result<ModalConfig> {
    if profile_override.is_none() {
        return Ok(read_modal_config()?);
    }

    let profile_override = profile_override.expect("checked above");
    let profiles = list_profiles()?;
    let (_, profile) = profiles
        .into_iter()
        .find(|(name, _)| name == profile_override)
        .ok_or_else(|| {
            let path = config_path()
                .map(|value| value.display().to_string())
                .unwrap_or_else(|_| "<unknown>".to_string());
            anyhow!("profile '{}' not found in {}", profile_override, path)
        })?;

    modal_config_from_profile(profile_override, profile)
}

pub fn config_path() -> Result<PathBuf> {
    Ok(get_config_path()?)
}

pub fn list_all_profiles() -> Result<Vec<(String, ModalProfile)>> {
    Ok(list_profiles()?)
}

fn modal_config_from_profile(profile_name: &str, profile: ModalProfile) -> Result<ModalConfig> {
    let server_url = profile
        .server_url
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or("https://api.modal.com")
        .to_string();
    let token_id = profile
        .token_id
        .clone()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| anyhow!("profile '{}' is missing token_id", profile_name))?;
    let token_secret = profile
        .token_secret
        .clone()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| anyhow!("profile '{}' is missing token_secret", profile_name))?;

    Ok(ModalConfig {
        profile: profile_name.to_string(),
        server_url,
        token_id,
        token_secret,
        environment: profile.environment.filter(|value| !value.trim().is_empty()),
        image_builder_version: profile
            .image_builder_version
            .filter(|value| !value.trim().is_empty()),
        loglevel: profile.loglevel.filter(|value| !value.trim().is_empty()),
        task_command_router_insecure: profile.task_command_router_insecure.unwrap_or(false),
    })
}

pub fn write_profile(
    profile_name: &str,
    profile: &ModalProfile,
    activate: bool,
    preserve_existing: bool,
) -> Result<()> {
    let path = config_path()?;
    let content = std::fs::read_to_string(&path).unwrap_or_default();
    let mut root: toml::Table = if content.trim().is_empty() {
        toml::Table::new()
    } else {
        toml::from_str(&content).with_context(|| format!("failed to parse {}", path.display()))?
    };

    if activate {
        for (_, value) in root.iter_mut() {
            if let Some(table) = value.as_table_mut() {
                table.insert("active".to_string(), toml::Value::Boolean(false));
            }
        }
    }

    let mut new_profile = profile.clone();
    if activate {
        new_profile.active = Some(true);
    } else if preserve_existing {
        let existing_active = root
            .get(profile_name)
            .and_then(toml::Value::as_table)
            .and_then(|table| table.get("active"))
            .and_then(toml::Value::as_bool);
        new_profile.active = existing_active.or(new_profile.active);
    }

    root.insert(
        profile_name.to_string(),
        toml::Value::try_from(new_profile)
            .with_context(|| format!("failed to serialize profile '{}'", profile_name))?,
    );

    let content = toml::to_string_pretty(&root).context("failed to encode modal config")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    std::fs::write(&path, content).with_context(|| format!("failed to write {}", path.display()))
}
