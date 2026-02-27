use anyhow::anyhow;
use modal_rs::{
    App, DictCreateOptions, Error as ModalError, Image, ImageDockerfileCommandsOptions,
    ModalClient, output,
};
use serde::{Deserialize, Serialize};

const IMAGE_CONFIG_DICT: &str = "agi-config";
const BASE_IMAGE_ALIAS: &str = "base";
const CODEX_IMAGE_ALIAS: &str = "codex";
const CLAUDE_IMAGE_ALIAS: &str = "claude";
const CURSOR_IMAGE_ALIAS: &str = "cursor";
const BASE_IMAGE_TAG: &str = "python:3.12-slim";
const DEFAULT_WORKDIR: &str = "/workdir";

const DEFAULT_APT_PACKAGES: &[&str] = &[
    "git",
    "curl",
    "ca-certificates",
    "gnupg",
    "openssh-server",
    "build-essential",
    "jq",
    "ripgrep",
];

const DEFAULT_ENV: &[(&str, &str)] = &[
    (
        "PATH",
        "/root/.local/bin:/usr/local/bin:/usr/local/sbin:/root/.cargo/bin:$PATH",
    ),
    ("SHELL", "/bin/bash"),
    ("IS_SANDBOX", "1"),
    ("HOME", "/root"),
];

const RUST_RUNTIME_COMMANDS: &[&str] =
    &["curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal"];

const NODE_RUNTIME_COMMANDS: &[&str] = &[
    "mkdir -p /etc/apt/keyrings",
    "curl -fsSL https://deb.nodesource.com/gpgkey/nodesource-repo.gpg.key | gpg --dearmor -o /etc/apt/keyrings/nodesource.gpg",
    "echo 'deb [signed-by=/etc/apt/keyrings/nodesource.gpg] https://deb.nodesource.com/node_24.x nodistro main' | tee /etc/apt/sources.list.d/nodesource.list",
    "curl -fsSL https://cli.github.com/packages/githubcli-archive-keyring.gpg | gpg --dearmor -o /etc/apt/keyrings/githubcli-archive-keyring.gpg",
    "chmod go+r /etc/apt/keyrings/githubcli-archive-keyring.gpg",
    "echo \"deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/githubcli-archive-keyring.gpg] https://cli.github.com/packages stable main\" | tee /etc/apt/sources.list.d/github-cli.list > /dev/null",
    "apt-get update && apt-get install -y --no-install-recommends nodejs gh && rm -rf /var/lib/apt/lists/*",
];

const PROFILE_PATH_COMMANDS: &[&str] = &[
    "echo 'export PATH=/root/.local/bin:/usr/local/bin:/usr/local/sbin:/root/.cargo/bin:$PATH' >> /root/.profile",
];

const SSH_PREP_COMMANDS: &[&str] = &[
    "mkdir -p /root/.ssh /run/sshd /etc/ssh/sshd_config.d",
    "echo 'AcceptEnv *' > /etc/ssh/sshd_config.d/accept-env.conf",
    "chmod 700 /root/.ssh",
    "test -f /root/.ssh/authorized_keys && chmod 600 /root/.ssh/authorized_keys || true",
];

const GIT_DEFAULT_COMMANDS: &[&str] = &[
    "git config --global init.defaultBranch main",
    "git config --global pull.rebase false",
];

const CODEX_ENV: &[(&str, &str)] = &[("CODEX_HOME", "/root/.codex")];

const CODEX_COMMANDS: &[&str] = &[
    "npm install -g @openai/codex@alpha",
    "mkdir -p /root/.codex",
];

const CLAUDE_COMMANDS: &[&str] = &[
    "npm install -g @anthropic-ai/claude-code@latest",
    "mkdir -p /root/.claude",
];

const CURSOR_COMMANDS: &[&str] = &[
    "curl -fsSL https://cursor.com/install | bash",
    "agent --version",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagedImageKind {
    Base,
    Codex,
    Claude,
    Cursor,
}

impl ManagedImageKind {
    pub const fn alias(self) -> &'static str {
        match self {
            Self::Base => BASE_IMAGE_ALIAS,
            Self::Codex => CODEX_IMAGE_ALIAS,
            Self::Claude => CLAUDE_IMAGE_ALIAS,
            Self::Cursor => CURSOR_IMAGE_ALIAS,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ImageBuildSelection {
    pub base: bool,
    pub codex: bool,
    pub claude: bool,
    pub cursor: bool,
}

impl ImageBuildSelection {
    pub const fn all() -> Self {
        Self {
            base: true,
            codex: true,
            claude: true,
            cursor: true,
        }
    }

    pub fn from_flags(base: bool, codex: bool, claude: bool, cursor: bool) -> Self {
        if !base && !codex && !claude && !cursor {
            return Self::all();
        }
        Self {
            base,
            codex,
            claude,
            cursor,
        }
    }

    pub fn validate(&self) -> anyhow::Result<()> {
        if !self.base && !self.codex && !self.claude && !self.cursor {
            return Err(anyhow!(
                "at least one target image must be selected: base, codex, claude, and/or cursor"
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct ImageBuildReport {
    pub base_image_id: Option<String>,
    pub codex_image_id: Option<String>,
    pub claude_image_id: Option<String>,
    pub cursor_image_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ImageConfigEntry {
    id: String,
}

pub struct ImageService<'m> {
    client: &'m mut ModalClient,
}

impl<'m> ImageService<'m> {
    pub fn new(client: &'m mut ModalClient) -> Self {
        Self { client }
    }

    pub async fn get_saved_image_id(
        &mut self,
        app: &App,
        kind: ManagedImageKind,
    ) -> anyhow::Result<Option<String>> {
        let mut config = self.config_dict(&app.environment).await?;
        let image_entry_result = config.get::<ImageConfigEntry>(kind.alias()).await;
        match image_entry_result {
            Ok(Some(entry)) => return Ok(Some(entry.id)),
            Ok(None) => {}
            Err(ModalError::Invalid(message)) if message.contains("pickle decode error") => {}
            Err(err) => return Err(err.into()),
        }

        if let Some(legacy_id) = config.get::<String>(kind.alias()).await? {
            return Ok(Some(legacy_id));
        }
        Ok(None)
    }

    pub async fn get_image_from_config(
        &mut self,
        app: &App,
        kind: ManagedImageKind,
    ) -> anyhow::Result<Image> {
        let Some(image_id) = self.get_saved_image_id(app, kind).await? else {
            return Err(anyhow!(
                "No saved image_id found for '{}' in dict '{}'",
                kind.alias(),
                IMAGE_CONFIG_DICT
            ));
        };
        Ok(Image::from_id(image_id))
    }

    pub async fn rebuild_images(
        &mut self,
        app: &App,
        selection: ImageBuildSelection,
    ) -> anyhow::Result<ImageBuildReport> {
        selection.validate()?;

        let mut report = ImageBuildReport::default();

        if selection.base {
            let image = self.build_base_image(app, true).await?;
            report.base_image_id = Some(image.id()?.to_string());
        }

        if selection.codex {
            let image = self.build_codex_image(app, true).await?;
            report.codex_image_id = Some(image.id()?.to_string());
        }

        if selection.claude {
            let image = self.build_claude_image(app, true).await?;
            report.claude_image_id = Some(image.id()?.to_string());
        }

        if selection.cursor {
            let image = self.build_cursor_image(app, true).await?;
            report.cursor_image_id = Some(image.id()?.to_string());
        }

        Ok(report)
    }

    pub async fn build_base_image(
        &mut self,
        app: &App,
        force_build: bool,
    ) -> anyhow::Result<Image> {
        let options = build_layer_options(force_build);
        let mut image = Image::from_registry(BASE_IMAGE_TAG);
        image = image.apt_install_with(DEFAULT_APT_PACKAGES.iter().copied(), options.clone())?;
        image = image.env(DEFAULT_ENV.iter().copied())?;
        image = image.run_commands_with(PROFILE_PATH_COMMANDS.iter().copied(), options.clone())?;
        image = image.run_commands_with(SSH_PREP_COMMANDS.iter().copied(), options.clone())?;
        if let Some(command) = remote_ssh_authorized_keys_command() {
            image = image.run_commands_with([command], options.clone())?;
        }
        image = image.run_commands_with(GIT_DEFAULT_COMMANDS.iter().copied(), options.clone())?;
        image = image.run_commands_with(RUST_RUNTIME_COMMANDS.iter().copied(), options.clone())?;
        image = image.run_commands_with(NODE_RUNTIME_COMMANDS.iter().copied(), options)?;
        image = image.workdir(DEFAULT_WORKDIR)?;
        image.build(self.client, app).await?;

        let image_id = image.id()?.to_string();
        self.set_saved_image_id(app, ManagedImageKind::Base, &image_id)
            .await?;
        Ok(image)
    }

    pub async fn build_codex_image(
        &mut self,
        app: &App,
        force_build: bool,
    ) -> anyhow::Result<Image> {
        let mut image = self.base_image_for_derived_build(app).await?;
        image = image.env(CODEX_ENV.iter().copied())?;
        image = image.run_commands_with(
            CODEX_COMMANDS.iter().copied(),
            build_layer_options(force_build),
        )?;
        image.build(self.client, app).await?;

        let image_id = image.id()?.to_string();
        self.set_saved_image_id(app, ManagedImageKind::Codex, &image_id)
            .await?;
        Ok(image)
    }

    pub async fn build_claude_image(
        &mut self,
        app: &App,
        force_build: bool,
    ) -> anyhow::Result<Image> {
        let mut image = self.base_image_for_derived_build(app).await?;
        image = image.run_commands_with(
            CLAUDE_COMMANDS.iter().copied(),
            build_layer_options(force_build),
        )?;
        image.build(self.client, app).await?;

        let image_id = image.id()?.to_string();
        self.set_saved_image_id(app, ManagedImageKind::Claude, &image_id)
            .await?;
        Ok(image)
    }

    pub async fn build_cursor_image(
        &mut self,
        app: &App,
        force_build: bool,
    ) -> anyhow::Result<Image> {
        let mut image = self.base_image_for_derived_build(app).await?;
        image = image.run_commands_with(
            CURSOR_COMMANDS.iter().copied(),
            build_layer_options(force_build),
        )?;
        image.build(self.client, app).await?;

        let image_id = image.id()?.to_string();
        self.set_saved_image_id(app, ManagedImageKind::Cursor, &image_id)
            .await?;
        Ok(image)
    }

    pub fn confirm_output_enabled() -> anyhow::Result<()> {
        if output::output_enabled() {
            Ok(())
        } else {
            Err(anyhow!(
                "modal-rs output is not enabled; image build logs will not stream"
            ))
        }
    }

    async fn base_image_for_derived_build(&mut self, app: &App) -> anyhow::Result<Image> {
        if let Some(base_id) = self.get_saved_image_id(app, ManagedImageKind::Base).await? {
            return Ok(Image::from_id(base_id));
        }

        self.build_base_image(app, false).await
    }

    async fn set_saved_image_id(
        &mut self,
        app: &App,
        kind: ManagedImageKind,
        image_id: &str,
    ) -> anyhow::Result<()> {
        let mut config = self.config_dict(&app.environment).await?;
        let value = ImageConfigEntry {
            id: image_id.to_string(),
        };
        config.put(kind.alias(), &value).await?;
        Ok(())
    }

    async fn config_dict(&mut self, environment: &str) -> anyhow::Result<modal_rs::Dict> {
        let dict = self
            .client
            .dicts()
            .from_name(
                IMAGE_CONFIG_DICT,
                environment,
                DictCreateOptions::create_if_missing(),
            )
            .await?;
        Ok(dict)
    }
}

fn build_layer_options(force_build: bool) -> ImageDockerfileCommandsOptions {
    ImageDockerfileCommandsOptions {
        force_build,
        ..ImageDockerfileCommandsOptions::default()
    }
}

fn remote_ssh_authorized_keys_command() -> Option<String> {
    let remote_url = std::env::var("REMOTE_SSH_AUTHORIZED_KEYS_URL").ok()?;
    let remote_url = remote_url.trim();
    if remote_url.is_empty() {
        return None;
    }
    Some(format!(
        "tmp_key=$(mktemp) && curl -fsSL {} > \"$tmp_key\" && mv \"$tmp_key\" /root/.ssh/authorized_keys",
        shell_quote(remote_url)
    ))
}

fn shell_quote(value: &str) -> String {
    if value.is_empty() {
        return "''".to_string();
    }

    if value.chars().all(is_shell_safe_char) {
        return value.to_string();
    }

    let escaped = value.replace('\'', "'\"'\"'");
    format!("'{escaped}'")
}

fn is_shell_safe_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(c, '_' | '@' | '%' | '+' | '=' | ':' | ',' | '.' | '/' | '-')
}

#[cfg(test)]
mod tests {
    use super::ImageService;

    #[test]
    fn confirm_output_enabled_succeeds_with_guard() {
        let _guard = modal_rs::enable_output();
        assert!(ImageService::confirm_output_enabled().is_ok());
    }

    #[test]
    fn confirm_output_enabled_fails_without_guard() {
        assert!(ImageService::confirm_output_enabled().is_err());
    }
}
