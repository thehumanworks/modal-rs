use std::collections::HashMap;

use modal_rs::{
    App, DictCreateOptions, Image, ModalClient, Sandbox, SandboxOptions, SecretFromNameOptions,
    Volume, VolumeFromNameOptions, VolumeFsVersion,
};
use uuid::Uuid;

use crate::config::ResolvedConfig;
use crate::source::write_file_to_sandbox;

#[derive(Debug, Clone, Copy)]
pub enum SandboxKind {
    Codex,
    ClaudeCode,
}

impl SandboxKind {
    pub fn label(&self) -> &'static str {
        match self {
            SandboxKind::Codex => "codex",
            SandboxKind::ClaudeCode => "claude",
        }
    }
}

macro_rules! modal_secret {
    ($name:tt, $client:ident, $environment:ident, $keys:expr) => {
        $client.secrets().from_name(
            $name,
            $environment,
            SecretFromNameOptions {
                required_keys: $keys,
            },
        )
    };
}

async fn login_from_local_codex_auth(
    client: &mut ModalClient,
    sandbox: &Sandbox,
) -> anyhow::Result<()> {
    #[allow(deprecated)]
    let local_codex_auth_file = std::env::home_dir()
        .ok_or_else(|| anyhow::anyhow!("HOME environment variable is not set"))?
        .join(".codex")
        .join("auth.json");
    let local_codex_auth_file_content = std::fs::read(local_codex_auth_file)?;
    write_file_to_sandbox(
        client,
        sandbox,
        "/root/.codex/auth.json",
        &local_codex_auth_file_content,
    )
    .await?;
    Ok(())
}

async fn create_workdir_volume(
    client: &mut ModalClient,
    app: &App,
    agent_harness: &str,
) -> anyhow::Result<Volume> {
    let cwd = std::env::current_dir()?;
    let cwd_str = cwd
        .components()
        .next_back()
        .ok_or_else(|| anyhow::anyhow!("Current directory is not a valid directory"))?
        .as_os_str()
        .to_string_lossy()
        .to_ascii_lowercase();
    let workdir_volume_name = format!("asi-{}-{}-{}", agent_harness, cwd_str, Uuid::new_v4());
    let workdir_volume = client
        .volumes()
        .from_name(
            &workdir_volume_name,
            &app.environment,
            VolumeFromNameOptions {
                create_if_missing: true,
                version: Some(VolumeFsVersion::V2),
            },
        )
        .await?;
    Ok(workdir_volume)
}

async fn create_claude_code_sandbox(
    client: &mut ModalClient,
    app: &App,
    image: Option<&Image>,
    resolved: &ResolvedConfig,
    name: &str,
) -> anyhow::Result<Sandbox> {
    let image_id = client
        .dicts()
        .from_name(
            "image-config",
            &app.environment,
            DictCreateOptions::default(),
        )
        .await?
        .get::<String>("claude_code")
        .await?
        .ok_or_else(|| anyhow::anyhow!("Image config for claude code not found"))?;
    let workdir_volume = create_workdir_volume(client, app, "claude").await?;

    let image = match image {
        Some(image) => image,
        None => &client.images().from_id(&image_id).await?,
    };

    let environment = app.environment.as_str();
    let claude_code_secret = modal_secret!(
        "claude-code",
        client,
        environment,
        vec!["CLAUDE_CODE_OAUTH_TOKEN".to_string()]
    )
    .await?;

    let github_secret = modal_secret!(
        "github",
        client,
        environment,
        vec!["GITHUB_TOKEN".to_string()]
    )
    .await?;

    let sandbox_options = SandboxOptions::default()
        .with_name(name)
        .with_unencrypted_ports(vec![22])
        .with_encrypted_ports(vec![3000, 4093, 5173, 8000, 8080, 8081])
        .with_env(HashMap::from_iter([(
            "IS_SANDBOX".to_string(),
            "1".to_string(),
        )]))
        .with_secrets(vec![claude_code_secret, github_secret])
        .with_timeout(resolved.timeout)
        .with_idle_timeout(resolved.idle_timeout)
        .with_volume(&workdir_volume, &resolved.workdir)
        .with_workdir(&resolved.workdir);

    let sandbox = client
        .sandboxes()
        .create(app, image, sandbox_options)
        .await?;
    Ok(sandbox)
}

async fn create_codex_sandbox(
    client: &mut ModalClient,
    app: &App,
    image: Option<&Image>,
    resolved: &ResolvedConfig,
    name: &str,
) -> anyhow::Result<Sandbox> {
    let image_id = client
        .dicts()
        .from_name(
            "image-config",
            &app.environment,
            DictCreateOptions::default(),
        )
        .await?
        .get::<String>("codex")
        .await?
        .ok_or_else(|| anyhow::anyhow!("Image config for codex not found"))?;
    let workdir_volume = create_workdir_volume(client, app, "codex").await?;

    let image = match image {
        Some(image) => image,
        None => &client.images().from_id(&image_id).await?,
    };

    let environment = app.environment.as_str();
    let github_secret = modal_secret!(
        "github",
        client,
        environment,
        vec!["GITHUB_TOKEN".to_string()]
    )
    .await?;
    let sandbox_options = SandboxOptions::default()
        .with_name(name)
        .with_unencrypted_ports(vec![22])
        .with_encrypted_ports(vec![3000, 4093, 5173, 8000, 8080, 8081])
        .with_secrets(vec![github_secret])
        .with_timeout(resolved.timeout)
        .with_idle_timeout(resolved.idle_timeout)
        .with_volume(&workdir_volume, &resolved.workdir)
        .with_workdir(&resolved.workdir);

    let sandbox = client
        .sandboxes()
        .create(app, image, sandbox_options)
        .await?;
    login_from_local_codex_auth(client, &sandbox).await?;
    Ok(sandbox)
}

async fn create_sandbox(
    kind: SandboxKind,
    client: &mut ModalClient,
    app: &App,
    image: Option<&Image>,
    resolved: &ResolvedConfig,
    name: &str,
) -> anyhow::Result<Sandbox> {
    match kind {
        SandboxKind::Codex => create_codex_sandbox(client, app, image, resolved, name).await,
        SandboxKind::ClaudeCode => {
            create_claude_code_sandbox(client, app, image, resolved, name).await
        }
    }
}

pub async fn create_many_sandboxes(
    client: &mut ModalClient,
    app: &App,
    image: Option<&Image>,
    batches: &[(SandboxKind, usize)],
    resolved: &ResolvedConfig,
) -> anyhow::Result<Vec<Sandbox>> {
    let futs: Vec<_> = batches
        .iter()
        .flat_map(|&(kind, count)| {
            let client = &*client;
            (0..count).enumerate().map(move |(i, _)| {
                let mut client = client.clone();
                let app = app.clone();
                let image = image.cloned();
                let name = format!("asi-{}-{}", kind.label(), i);
                async move {
                    create_sandbox(kind, &mut client, &app, image.as_ref(), resolved, &name).await
                }
            })
        })
        .collect();
    let results = futures_util::future::join_all(futs).await;
    results.into_iter().collect()
}
