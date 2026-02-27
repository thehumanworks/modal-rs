use anyhow::anyhow;
use modal_rs::{
    App, Image, ModalClient, Sandbox, SandboxInfo, SandboxListOptions, SandboxOptions, Secret,
    SecretFromMapOptions, SecretFromNameOptions, VolumeFromNameOptions,
};
use std::collections::HashMap;

const DEFAULT_TIMEOUT_SECS: u32 = 86_400;
const DEFAULT_IDLE_TIMEOUT_SECS: u32 = 7_200;
const DEFAULT_WORKDIR: &str = "/workspace";
const DEFAULT_ENCRYPTED_PORTS: &[u32] = &[3000, 4093, 5173, 8000, 8080];
const DEFAULT_UNENCRYPTED_PORTS: &[u32] = &[22];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxKind {
    Base,
    Codex,
    Claude,
    Cursor,
}

impl SandboxKind {
    fn config_mount(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Base => None,
            Self::Codex => Some(("dot-codex", "/root/.codex")),
            Self::Claude => Some(("dot-claude", "/root/.claude")),
            Self::Cursor => Some(("dot-cursor", "/root/.cursor")),
        }
    }
}

pub struct SandboxService<'m> {
    client: &'m mut ModalClient,
}

impl<'m> SandboxService<'m> {
    pub fn new(client: &'m mut ModalClient) -> Self {
        Self { client }
    }

    pub async fn create_sandbox(
        &mut self,
        app: &App,
        image: &Image,
        kind: SandboxKind,
        name: Option<&str>,
    ) -> anyhow::Result<Sandbox> {
        let mut options = SandboxOptions::default()
            .with_timeout(DEFAULT_TIMEOUT_SECS)
            .with_idle_timeout(DEFAULT_IDLE_TIMEOUT_SECS)
            .with_encrypted_ports(DEFAULT_ENCRYPTED_PORTS.to_vec())
            .with_unencrypted_ports(DEFAULT_UNENCRYPTED_PORTS.to_vec())
            .with_workdir(DEFAULT_WORKDIR);

        if let Some(name) = name {
            options = options.with_name(name);
        }

        if let Some((volume_name, mount_path)) = kind.config_mount() {
            let volume = self
                .client
                .volumes()
                .from_name(
                    volume_name,
                    &app.environment,
                    VolumeFromNameOptions::create_if_missing(),
                )
                .await?;
            options = options.with_volume(&volume, mount_path);
        }

        let mut secrets = vec![self.resolve_github_secret(&app.environment).await?];
        if kind == SandboxKind::Claude {
            let claude_secret = self
                .client
                .secrets()
                .from_name(
                    "claude-code",
                    &app.environment,
                    SecretFromNameOptions::default(),
                )
                .await?;
            secrets.push(claude_secret);
        }
        if kind == SandboxKind::Cursor {
            let cursor_secret = self
                .client
                .secrets()
                .from_name(
                    "cursor-agent",
                    &app.environment,
                    SecretFromNameOptions::default()
                        .with_required_keys(vec!["CURSOR_API_KEY".to_string()]),
                )
                .await?;
            secrets.push(cursor_secret);
        }
        if !secrets.is_empty() {
            options = options.with_secrets(secrets);
        }

        let sandbox = self.client.sandbox().create(app, image, options).await?;
        Ok(sandbox)
    }

    async fn resolve_github_secret(&mut self, environment: &str) -> anyhow::Result<Secret> {
        if let Ok(token) = std::env::var("GITHUB_TOKEN")
            && !token.trim().is_empty()
        {
            let mut env = HashMap::new();
            env.insert("GITHUB_TOKEN".to_string(), token);
            let secret = self
                .client
                .secrets()
                .from_map(env, environment, SecretFromMapOptions::default())
                .await?;
            return Ok(secret);
        }

        let secret = self
            .client
            .secrets()
            .from_name(
                "github",
                environment,
                SecretFromNameOptions::default()
                    .with_required_keys(vec!["GITHUB_TOKEN".to_string()]),
            )
            .await?;
        Ok(secret)
    }

    pub async fn list_sandboxes(
        &mut self,
        app: &App,
        include_finished: bool,
    ) -> anyhow::Result<Vec<SandboxInfo>> {
        let sandboxes = self
            .client
            .sandbox()
            .list(SandboxListOptions {
                app_id: Some(app.id.clone()),
                environment_name: Some(app.environment.clone()),
                include_finished,
                before_timestamp: None,
                tags: Vec::new(),
            })
            .await?;
        Ok(sandboxes)
    }

    pub async fn terminate_sandbox(&mut self, app: &App, sandbox_id: &str) -> anyhow::Result<()> {
        let sandboxes = self.list_sandboxes(app, true).await?;
        if !sandboxes.iter().any(|sandbox| sandbox.id == sandbox_id) {
            return Err(anyhow!(
                "sandbox '{}' was not found in app '{}' ({})",
                sandbox_id,
                app.name,
                app.environment
            ));
        }

        let sandbox = self.client.sandbox().from_id(sandbox_id).await?;
        sandbox.terminate(self.client).await?;
        Ok(())
    }

    pub async fn terminate_all_sandboxes(&mut self, app: &App) -> anyhow::Result<usize> {
        let sandboxes = self.list_sandboxes(app, false).await?;
        let mut terminated = 0usize;

        for sandbox_info in sandboxes {
            let sandbox = self.client.sandbox().from_id(&sandbox_info.id).await?;
            sandbox.terminate(self.client).await?;
            terminated += 1;
        }

        Ok(terminated)
    }
}
