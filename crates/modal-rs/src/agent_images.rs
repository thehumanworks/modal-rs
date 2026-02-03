//! Agent image helpers for Modal sandboxes.

use std::collections::HashMap;
use std::str::FromStr;

use crate::app::App;
use crate::client::{AppOptions, ModalClient};
use crate::dict::DictCreateOptions;
use crate::error::{Error, Result};
use crate::image::Image;
use tonic::Code;

/// Default Modal app used for building agent images.
pub const DEFAULT_IMAGE_BUILDER_APP: &str = "image-builder";

/// Default base image tag for agent images.
pub const DEFAULT_BASE_IMAGE_TAG: &str = "python:3.12-slim-bookworm";

/// Default PATH for agent images (no `$PATH` expansion in ENV).
pub const DEFAULT_PATH: &str = "/root/.local/bin:/usr/local/bin:/usr/local/sbin:/usr/local/go/bin:/root/.cargo/bin:/usr/sbin:/usr/bin:/sbin:/bin";

/// Default working directory for agent sandboxes.
pub const DEFAULT_WORKDIR: &str = "/workdir";

/// Default apt packages for agent images.
pub const DEFAULT_APT_PACKAGES: &[&str] = &[
    // Version control & collaboration
    "git",
    "gh",
    "bash",
    // Networking & download
    "curl",
    "wget",
    "ca-certificates",
    "gnupg",
    "openssh-server",
    // C/C++ build toolchain (gcc, g++, make, libc-dev)
    "build-essential",
    // Utilities
    "jq",
    "yq",
    "ripgrep",
    "tree",
    "zip",
    "unzip",
    "less",
];

/// Default environment variables for agent images.
pub const DEFAULT_ENV: &[(&str, &str)] = &[
    ("PATH", DEFAULT_PATH),
    ("IS_SANDBOX", "1"),
    ("HOME", "/root"),
];

/// Default language runtimes to install in agent images.
pub const DEFAULT_LANGUAGE_RUNTIMES: &[&str] = &["nodejs", "rust", "go"];

const IMAGE_CONFIG_DICT: &str = "image-config";

const RUST_RUNTIME_COMMANDS: &[&str] =
    &["curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y"];
const GO_RUNTIME_COMMANDS: &[&str] =
    &["curl -fsSL https://go.dev/dl/go1.25.6.linux-amd64.tar.gz | tar -xz -C /usr/local"];
const NODE_RUNTIME_COMMANDS: &[&str] = &[
    "mkdir -p /etc/apt/keyrings",
    "curl -fsSL https://deb.nodesource.com/gpgkey/nodesource-repo.gpg.key | gpg --dearmor -o /etc/apt/keyrings/nodesource.gpg",
    "echo 'deb [signed-by=/etc/apt/keyrings/nodesource.gpg] https://deb.nodesource.com/node_24.x nodistro main' | tee /etc/apt/sources.list.d/nodesource.list",
    "apt-get update && apt-get install -y nodejs",
];

/// Supported agent image kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentImageKind {
    Base,
    Codex,
    ClaudeCode,
    Gemini,
    Opencode,
}

impl AgentImageKind {
    /// Parse a user-provided alias into an agent image kind.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_lowercase().as_str() {
            "base" => Some(Self::Base),
            "codex" => Some(Self::Codex),
            "claude_code" | "claude-code" => Some(Self::ClaudeCode),
            "gemini" => Some(Self::Gemini),
            "opencode" => Some(Self::Opencode),
            _ => None,
        }
    }

    /// Dict key for storing the latest image ID.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Codex => "codex",
            Self::ClaudeCode => "claude_code",
            Self::Gemini => "gemini",
            Self::Opencode => "opencode",
        }
    }

    /// Canonical names for help/validation messages.
    pub const fn names() -> &'static [&'static str] {
        &["base", "codex", "claude_code", "gemini", "opencode"]
    }
}

impl FromStr for AgentImageKind {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self> {
        Self::parse(value).ok_or_else(|| {
            Error::Invalid(format!(
                "unknown agent image '{}'; expected one of: {}",
                value,
                Self::names().join(", ")
            ))
        })
    }
}

/// Options for building the base agent image.
#[derive(Debug, Clone, Default)]
pub struct BaseImageOptions {
    pub apt_packages: Option<Vec<String>>,
    pub env: Option<HashMap<String, String>>,
    pub languages: Option<Vec<String>>,
    pub workdir: Option<String>,
}

/// Builder for composing agent images.
#[derive(Debug, Clone)]
pub struct AgentImageBuilder {
    image: Image,
}

impl AgentImageBuilder {
    /// Create a builder with the default base image tag.
    pub fn new() -> Self {
        Self::from_image(Image::from_registry(DEFAULT_BASE_IMAGE_TAG))
    }

    /// Create a builder from an existing Image.
    pub fn from_image(image: Image) -> Self {
        Self { image }
    }

    /// Create a builder from an existing image ID.
    pub fn from_id(image_id: impl Into<String>) -> Self {
        Self::from_image(Image::from_id(image_id))
    }

    /// Create a builder from the latest stored base image ID.
    pub async fn from_base_image(client: &mut ModalClient, environment: &str) -> Result<Self> {
        let base_image_id = get_image_id(client, environment, AgentImageKind::Base.key())
            .await?
            .ok_or_else(|| Error::Invalid("Base image ID not found".to_string()))?;
        Ok(Self::from_id(base_image_id))
    }

    /// Install apt packages.
    pub fn with_apt_install<I, S>(mut self, packages: I) -> Result<Self>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.image = self.image.apt_install(packages)?;
        Ok(self)
    }

    /// Set environment variables.
    pub fn with_env<I, K, V>(mut self, env: I) -> Result<Self>
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        self.image = self.image.env(env)?;
        Ok(self)
    }

    /// Add PATH to .profile for interactive sessions.
    pub fn with_profile_path(mut self) -> Result<Self> {
        self.image = self.image.run_commands([format!(
            "echo 'export PATH={DEFAULT_PATH}:$PATH' >> /root/.profile"
        )])?;
        Ok(self)
    }

    /// Install language runtimes.
    pub fn with_language_runtimes<I, S>(mut self, languages: I) -> Result<Self>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        for language in languages {
            let Some(commands) = language_runtime_commands(language.as_ref()) else {
                continue;
            };
            self.image = self.image.run_commands(commands.iter().copied())?;
        }
        Ok(self)
    }

    /// Install the OpenAI Codex CLI.
    pub fn with_codex(mut self) -> Result<Self> {
        self.image = self.image.env([("CODEX_HOME", "/root/.codex")])?;
        self.image = self.image.run_commands([
            "npm install -g @openai/codex@alpha",
            "mkdir -p /root/.codex",
        ])?;
        Ok(self)
    }

    /// Install the Opencode CLI.
    pub fn with_opencode(mut self) -> Result<Self> {
        self.image = self
            .image
            .env([("PATH", format!("/root/.opencode/bin:{DEFAULT_PATH}"))])?;
        self.image = self.image.run_commands([
            "bash -lc 'set -euxo pipefail; curl -fsSL https://opencode.ai/install | bash'",
            "mkdir -p /root/.opencode",
            "ln -s /root/.opencode/bin/opencode /usr/local/bin/opencode",
            "chmod +x /usr/local/bin/opencode",
        ])?;
        Ok(self)
    }

    /// Install the Claude Code CLI.
    pub fn with_claude_code(mut self) -> Result<Self> {
        self.image = self.image.env([("IS_SANDBOX", "1")])?;
        self.image = self.image.run_commands([
            "npm install -g @anthropic-ai/claude-code@latest",
            "mkdir -p /root/.claude",
        ])?;
        Ok(self)
    }

    /// Install the Gemini CLI.
    pub fn with_gemini(mut self) -> Result<Self> {
        self.image = self.image.env([("IS_SANDBOX", "1")])?;
        self.image = self.image.run_commands([
            "npm install -g @google/gemini-cli@nightly",
            "mkdir -p /root/.gemini",
        ])?;
        Ok(self)
    }

    /// Set the working directory for the image.
    pub fn with_workdir(mut self, workdir: impl Into<String>) -> Result<Self> {
        self.image = self.image.workdir(workdir)?;
        Ok(self)
    }

    /// Build the image on Modal and return the Image handle.
    pub async fn build(
        mut self,
        client: &mut ModalClient,
        app: &App,
        entrypoint: Option<Vec<String>>,
    ) -> Result<Image> {
        if let Some(entrypoint) = entrypoint {
            self.image = self.image.entrypoint(entrypoint)?;
        }
        self.image.build(client, app).await?;
        Ok(self.image)
    }
}

impl Default for AgentImageBuilder {
    fn default() -> Self {
        Self::new()
    }
}

/// Ensure the image builder app exists and return it.
pub async fn ensure_image_builder_app(
    client: &mut ModalClient,
    environment: &str,
    app_name: &str,
) -> Result<App> {
    client
        .app()
        .from_name(app_name, environment, AppOptions::create_if_missing())
        .await
}

/// Get the latest stored image ID for the given name.
pub async fn get_image_id(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
) -> Result<Option<String>> {
    let mut dict = client
        .dicts()
        .from_name(
            IMAGE_CONFIG_DICT,
            environment,
            DictCreateOptions::create_if_missing(),
        )
        .await?;
    dict.get::<String>(name).await
}

/// Store an image ID for the given name.
pub async fn set_image_id(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
    image_id: &str,
) -> Result<()> {
    let mut dict = client
        .dicts()
        .from_name(
            IMAGE_CONFIG_DICT,
            environment,
            DictCreateOptions::create_if_missing(),
        )
        .await?;
    let image_id = image_id.to_string();
    dict.put(name, &image_id).await?;
    Ok(())
}

/// Build the base agent image and store its ID.
pub async fn build_base_image(
    client: &mut ModalClient,
    environment: &str,
    app: &App,
    options: BaseImageOptions,
) -> Result<Image> {
    let apt_packages = options
        .apt_packages
        .unwrap_or_else(|| DEFAULT_APT_PACKAGES.iter().map(|s| s.to_string()).collect());
    let env = options.env.unwrap_or_else(default_env_map);
    let languages = options.languages.unwrap_or_else(|| {
        DEFAULT_LANGUAGE_RUNTIMES
            .iter()
            .map(|s| s.to_string())
            .collect()
    });
    let workdir = options
        .workdir
        .unwrap_or_else(|| DEFAULT_WORKDIR.to_string());

    let builder = AgentImageBuilder::new()
        .with_apt_install(apt_packages)?
        .with_env(env)?
        .with_profile_path()?
        .with_language_runtimes(languages)?
        .with_workdir(workdir)?;

    let image = builder.build(client, app, None).await?;
    set_image_id(client, environment, AgentImageKind::Base.key(), image.id()?).await?;
    Ok(image)
}

/// Build the Codex agent image and store its ID.
pub async fn build_codex_image(
    client: &mut ModalClient,
    environment: &str,
    app: &App,
) -> Result<Image> {
    let base_id = ensure_base_image_id(client, environment, app).await?;
    let builder = AgentImageBuilder::from_id(base_id).with_codex()?;
    let image = builder.build(client, app, None).await?;
    set_image_id(
        client,
        environment,
        AgentImageKind::Codex.key(),
        image.id()?,
    )
    .await?;
    Ok(image)
}

/// Build the Claude Code agent image and store its ID.
pub async fn build_claude_code_image(
    client: &mut ModalClient,
    environment: &str,
    app: &App,
) -> Result<Image> {
    let base_id = ensure_base_image_id(client, environment, app).await?;
    let builder = AgentImageBuilder::from_id(base_id).with_claude_code()?;
    let image = builder.build(client, app, None).await?;
    set_image_id(
        client,
        environment,
        AgentImageKind::ClaudeCode.key(),
        image.id()?,
    )
    .await?;
    Ok(image)
}

/// Build the Gemini agent image and store its ID.
pub async fn build_gemini_image(
    client: &mut ModalClient,
    environment: &str,
    app: &App,
) -> Result<Image> {
    let base_id = ensure_base_image_id(client, environment, app).await?;
    let builder = AgentImageBuilder::from_id(base_id).with_gemini()?;
    let image = builder.build(client, app, None).await?;
    set_image_id(
        client,
        environment,
        AgentImageKind::Gemini.key(),
        image.id()?,
    )
    .await?;
    Ok(image)
}

/// Build the Opencode agent image and store its ID.
pub async fn build_opencode_image(
    client: &mut ModalClient,
    environment: &str,
    app: &App,
) -> Result<Image> {
    let base_id = ensure_base_image_id(client, environment, app).await?;
    let builder = AgentImageBuilder::from_id(base_id).with_opencode()?;
    let image = builder.build(client, app, None).await?;
    set_image_id(
        client,
        environment,
        AgentImageKind::Opencode.key(),
        image.id()?,
    )
    .await?;
    Ok(image)
}

/// Get or build the base agent image.
pub async fn get_base_image(
    client: &mut ModalClient,
    environment: &str,
    app: &App,
    use_latest: bool,
) -> Result<Image> {
    if use_latest
        && let Some(image) = get_stored_image(client, environment, AgentImageKind::Base).await?
    {
        return Ok(image);
    }
    build_base_image(client, environment, app, BaseImageOptions::default()).await
}

/// Get or build the Codex agent image.
pub async fn get_codex_image(
    client: &mut ModalClient,
    environment: &str,
    app: &App,
    use_latest: bool,
) -> Result<Image> {
    if use_latest
        && let Some(image) = get_stored_image(client, environment, AgentImageKind::Codex).await?
    {
        return Ok(image);
    }
    build_codex_image(client, environment, app).await
}

/// Get or build the Claude Code agent image.
pub async fn get_claude_code_image(
    client: &mut ModalClient,
    environment: &str,
    app: &App,
    use_latest: bool,
) -> Result<Image> {
    if use_latest
        && let Some(image) =
            get_stored_image(client, environment, AgentImageKind::ClaudeCode).await?
    {
        return Ok(image);
    }
    build_claude_code_image(client, environment, app).await
}

/// Get or build the Gemini agent image.
pub async fn get_gemini_image(
    client: &mut ModalClient,
    environment: &str,
    app: &App,
    use_latest: bool,
) -> Result<Image> {
    if use_latest
        && let Some(image) = get_stored_image(client, environment, AgentImageKind::Gemini).await?
    {
        return Ok(image);
    }
    build_gemini_image(client, environment, app).await
}

/// Get or build the Opencode agent image.
pub async fn get_opencode_image(
    client: &mut ModalClient,
    environment: &str,
    app: &App,
    use_latest: bool,
) -> Result<Image> {
    if use_latest
        && let Some(image) = get_stored_image(client, environment, AgentImageKind::Opencode).await?
    {
        return Ok(image);
    }
    build_opencode_image(client, environment, app).await
}

/// Resolve an agent image by kind.
pub async fn resolve_agent_image(
    client: &mut ModalClient,
    environment: &str,
    app: &App,
    kind: AgentImageKind,
    use_latest: bool,
) -> Result<Image> {
    match kind {
        AgentImageKind::Base => get_base_image(client, environment, app, use_latest).await,
        AgentImageKind::Codex => get_codex_image(client, environment, app, use_latest).await,
        AgentImageKind::ClaudeCode => {
            get_claude_code_image(client, environment, app, use_latest).await
        }
        AgentImageKind::Gemini => get_gemini_image(client, environment, app, use_latest).await,
        AgentImageKind::Opencode => get_opencode_image(client, environment, app, use_latest).await,
    }
}

fn default_env_map() -> HashMap<String, String> {
    DEFAULT_ENV
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn language_runtime_commands(language: &str) -> Option<&'static [&'static str]> {
    match language {
        "rust" => Some(RUST_RUNTIME_COMMANDS),
        "go" => Some(GO_RUNTIME_COMMANDS),
        "nodejs" => Some(NODE_RUNTIME_COMMANDS),
        _ => None,
    }
}

async fn ensure_base_image_id(
    client: &mut ModalClient,
    environment: &str,
    app: &App,
) -> Result<String> {
    if let Some(image) = get_stored_image(client, environment, AgentImageKind::Base).await? {
        return Ok(image.id()?.to_string());
    }
    let image = build_base_image(client, environment, app, BaseImageOptions::default()).await?;
    Ok(image.id()?.to_string())
}

async fn get_stored_image(
    client: &mut ModalClient,
    environment: &str,
    kind: AgentImageKind,
) -> Result<Option<Image>> {
    let Some(id) = get_image_id(client, environment, kind.key()).await? else {
        return Ok(None);
    };
    match client.image().from_id(&id).await {
        Ok(image) => Ok(Some(image)),
        Err(err) if is_not_found(&err) => Ok(None),
        Err(err) => Err(err),
    }
}

fn is_not_found(err: &Error) -> bool {
    matches!(err, Error::Status(status) if status.code() == Code::NotFound)
}

#[cfg(test)]
mod tests {
    use super::AgentImageKind;

    #[test]
    fn parse_agent_image_kind_aliases() {
        assert_eq!(AgentImageKind::parse("codex"), Some(AgentImageKind::Codex));
        assert_eq!(
            AgentImageKind::parse("claude_code"),
            Some(AgentImageKind::ClaudeCode)
        );
        assert_eq!(
            AgentImageKind::parse("claude-code"),
            Some(AgentImageKind::ClaudeCode)
        );
        assert_eq!(
            AgentImageKind::parse("gemini"),
            Some(AgentImageKind::Gemini)
        );
        assert_eq!(
            AgentImageKind::parse("opencode"),
            Some(AgentImageKind::Opencode)
        );
    }

    #[test]
    fn parse_agent_image_kind_unknown() {
        assert_eq!(AgentImageKind::parse("unknown"), None);
    }
}
