use anyhow::anyhow;
use modal_rs::{
    App, Image, ModalClient, Sandbox, SandboxInfo, SandboxListOptions, SandboxOptions,
    SandboxTunnel, Secret, SecretFromMapOptions, SecretFromNameOptions, VolumeFromNameOptions,
};
use std::collections::HashMap;

const DEFAULT_TIMEOUT_SECS: u32 = 86_400;
const DEFAULT_IDLE_TIMEOUT_SECS: u32 = 7_200;
const DEFAULT_WORKDIR: &str = "/workspace";
const DEFAULT_ENCRYPTED_PORTS: &[u32] = &[3000, 4093, 5174, 8000, 8080];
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SandboxPortConfig {
    pub encrypted_ports: Option<Vec<u32>>,
    pub unencrypted_ports: Option<Vec<u32>>,
    pub h2_ports: Option<Vec<u32>>,
}

impl SandboxPortConfig {
    pub fn new(
        encrypted_ports: Option<Vec<u32>>,
        unencrypted_ports: Option<Vec<u32>>,
        h2_ports: Option<Vec<u32>>,
    ) -> Self {
        Self {
            encrypted_ports,
            unencrypted_ports,
            h2_ports,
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
        ports: SandboxPortConfig,
    ) -> anyhow::Result<Sandbox> {
        let (encrypted_ports, unencrypted_ports, h2_ports) = resolve_sandbox_ports(ports);
        let mut options = SandboxOptions::default()
            .with_timeout(DEFAULT_TIMEOUT_SECS)
            .with_idle_timeout(DEFAULT_IDLE_TIMEOUT_SECS)
            .with_encrypted_ports(encrypted_ports)
            .with_unencrypted_ports(unencrypted_ports)
            .with_workdir(DEFAULT_WORKDIR);
        if let Some(h2_ports) = h2_ports {
            options = options.with_h2_ports(h2_ports);
        }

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
        self.ensure_sandbox_exists(app, sandbox_id).await?;

        let sandbox = self.client.sandbox().from_id(sandbox_id).await?;
        sandbox.terminate(self.client).await?;
        Ok(())
    }

    pub async fn get_sandbox_tunnels(
        &mut self,
        app: &App,
        sandbox_id: &str,
        timeout_secs: f32,
    ) -> anyhow::Result<HashMap<u32, SandboxTunnel>> {
        self.ensure_sandbox_exists(app, sandbox_id).await?;

        let sandbox = self.client.sandbox().from_id(sandbox_id).await?;
        let tunnels = sandbox.tunnels(self.client, timeout_secs).await?;
        Ok(tunnels)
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

    async fn ensure_sandbox_exists(&mut self, app: &App, sandbox_id: &str) -> anyhow::Result<()> {
        let sandboxes = self.list_sandboxes(app, true).await?;
        if sandboxes.iter().any(|sandbox| sandbox.id == sandbox_id) {
            return Ok(());
        }

        Err(anyhow!(
            "sandbox '{}' was not found in app '{}' ({})",
            sandbox_id,
            app.name,
            app.environment
        ))
    }
}

fn resolve_sandbox_ports(ports: SandboxPortConfig) -> (Vec<u32>, Vec<u32>, Option<Vec<u32>>) {
    let encrypted_ports = ports
        .encrypted_ports
        .unwrap_or_else(|| DEFAULT_ENCRYPTED_PORTS.to_vec());
    let unencrypted_ports = ports
        .unencrypted_ports
        .unwrap_or_else(|| DEFAULT_UNENCRYPTED_PORTS.to_vec());
    (encrypted_ports, unencrypted_ports, ports.h2_ports)
}

#[cfg(test)]
mod tests {
    use super::{SandboxPortConfig, resolve_sandbox_ports};

    #[test]
    fn resolve_sandbox_ports_uses_defaults() {
        let (encrypted_ports, unencrypted_ports, h2_ports) =
            resolve_sandbox_ports(SandboxPortConfig::default());
        assert_eq!(encrypted_ports, vec![3000, 4093, 5174, 8000, 8080]);
        assert_eq!(unencrypted_ports, vec![22]);
        assert_eq!(h2_ports, None);
    }

    #[test]
    fn resolve_sandbox_ports_prefers_custom_values() {
        let config =
            SandboxPortConfig::new(Some(vec![9000]), Some(vec![2022]), Some(vec![8443, 9443]));
        let (encrypted_ports, unencrypted_ports, h2_ports) = resolve_sandbox_ports(config);
        assert_eq!(encrypted_ports, vec![9000]);
        assert_eq!(unencrypted_ports, vec![2022]);
        assert_eq!(h2_ports, Some(vec![8443, 9443]));
    }
}
