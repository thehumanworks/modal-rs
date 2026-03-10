//! Agent image helpers for Modal sandboxes.

use std::collections::HashMap;
use std::str::FromStr;

use crate::app::App;
use crate::client::{AppOptions, ModalClient};
use crate::dict::DictCreateOptions;
use crate::error::{Error, Result};
use crate::image::Image;
use sha2::{Digest, Sha256};
use tonic::Code;

/// Default Modal app used for building agent images.
pub const DEFAULT_IMAGE_BUILDER_APP: &str = "image-builder";

/// Default base image tag for agent images.
pub const DEFAULT_BASE_IMAGE_TAG: &str = "python:3.12-slim-bookworm";

/// Default PATH for agent images (no `$PATH` expansion in ENV).
pub const DEFAULT_PATH: &str = "/root/.bun/bin:/root/.local/bin:/usr/local/bin:/usr/local/sbin:/usr/local/go/bin:/root/.cargo/bin:/usr/sbin:/usr/bin:/sbin:/bin";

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
    "ca-certificates",
    "gnupg",
    "openssh-server",
    "openssh-client",
    // C/C++ build toolchain (gcc, g++, make, libc-dev)
    "build-essential",
    // Utilities
    "jq",
    "yq",
    "ripgrep",
    "zip",
    "unzip",
    // Debugging & networking
    "procps",
    "iproute2",
    "dnsutils",
];

/// Default environment variables for agent images.
pub const DEFAULT_ENV: &[(&str, &str)] = &[
    ("PATH", DEFAULT_PATH),
    ("IS_SANDBOX", "1"),
    ("HOME", "/root"),
];

/// Default language runtimes to install in agent images.
pub const DEFAULT_LANGUAGE_RUNTIMES: &[&str] = &["nodejs", "bun", "rust", "go"];

const IMAGE_CONFIG_DICT: &str = "image-config";
const BASE_IMAGE_CACHE_VERSION: &str = "v1";

const RUST_RUNTIME_COMMANDS: &[&str] = &[
    "bash -lc 'set -euo pipefail; curl --proto \"=https\" --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y'",
];
const GO_RUNTIME_COMMANDS: &[&str] = &[
    "bash -lc 'set -euo pipefail; arch=$(uname -m); case $arch in x86_64|amd64) arch=amd64;; aarch64|arm64) arch=arm64;; *) echo \"unsupported architecture\" >&2; exit 1;; esac; curl -fsSL https://go.dev/dl/go1.25.6.linux-${arch}.tar.gz | tar -xz -C /usr/local'",
];
const NODE_RUNTIME_COMMANDS: &[&str] = &[
    "bash -lc 'set -euo pipefail; mkdir -p /etc/apt/keyrings; curl -fsSL https://deb.nodesource.com/gpgkey/nodesource-repo.gpg.key | gpg --dearmor -o /etc/apt/keyrings/nodesource.gpg; echo \"deb [signed-by=/etc/apt/keyrings/nodesource.gpg] https://deb.nodesource.com/node_24.x nodistro main\" | tee /etc/apt/sources.list.d/nodesource.list; apt-get update; apt-get install -y nodejs; rm -rf /var/lib/apt/lists/*'",
];
const BUN_RUNTIME_COMMANDS: &[&str] = &[
    "bash -lc 'set -euo pipefail; export BUN_INSTALL=/root/.bun; curl -fsSL https://bun.sh/install | bash'",
];
const UV_COMMANDS: &[&str] = &["python -m pip install --no-cache-dir uv"];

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
        let config = resolve_base_image_config(BaseImageOptions::default());
        let base_image_id = get_image_id(client, environment, &config.dict_key())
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

    /// Install Python tooling (uv).
    pub fn with_uv(mut self) -> Result<Self> {
        self.image = self.image.run_commands(UV_COMMANDS.iter().copied())?;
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

/// Get the latest stored image ID for the given agent image kind without building.
pub async fn get_agent_image_id(
    client: &mut ModalClient,
    environment: &str,
    kind: AgentImageKind,
) -> Result<Option<String>> {
    get_image_id(client, environment, kind.key()).await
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

/// Store an agent image ID for the current base image configuration.
pub async fn set_agent_image_id(
    client: &mut ModalClient,
    environment: &str,
    kind: AgentImageKind,
    image_id: &str,
) -> Result<()> {
    match kind {
        AgentImageKind::Base => {
            let config = resolve_base_image_config(BaseImageOptions::default());
            set_image_id(client, environment, &config.dict_key(), image_id).await?;
        }
        _ => {
            let base_id = get_base_image_id_for_config(client, environment)
                .await?
                .ok_or_else(|| {
                    Error::Invalid(
                        "Base image ID not found; build the base image first.".to_string(),
                    )
                })?;
            let dict_key = derived_image_dict_key(kind, &base_id);
            set_image_id(client, environment, &dict_key, image_id).await?;
        }
    }
    set_image_id(client, environment, kind.key(), image_id).await?;
    Ok(())
}

/// Build the base agent image and store its ID.
pub async fn build_base_image(
    client: &mut ModalClient,
    environment: &str,
    app: &App,
    options: BaseImageOptions,
) -> Result<Image> {
    unsafe { std::env::set_var("MODAL_FORCE_BUILD", "1") };
    let config = resolve_base_image_config(options);
    let dict_key = config.dict_key();
    let BaseImageConfig {
        apt_packages,
        env,
        languages,
        workdir,
        ..
    } = config;
    let builder = AgentImageBuilder::new()
        .with_apt_install(apt_packages)?
        .with_env(env)?
        .with_profile_path()?
        .with_language_runtimes(languages)?
        .with_uv()?
        .with_workdir(workdir)?;

    let image = builder.build(client, app, None).await?;
    set_image_id(client, environment, &dict_key, image.id()?).await?;
    set_image_id(client, environment, AgentImageKind::Base.key(), image.id()?).await?;
    Ok(image)
}

/// Build the Codex agent image and store its ID.
pub async fn build_codex_image(
    client: &mut ModalClient,
    environment: &str,
    app: &App,
) -> Result<Image> {
    unsafe { std::env::set_var("MODAL_FORCE_BUILD", "1") };
    let base_id = ensure_base_image_id(client, environment, app).await?;
    let dict_key = derived_image_dict_key(AgentImageKind::Codex, &base_id);
    let builder = AgentImageBuilder::from_id(base_id.as_str()).with_codex()?;
    let image = builder.build(client, app, None).await?;
    set_image_id(client, environment, &dict_key, image.id()?).await?;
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
    unsafe { std::env::set_var("MODAL_FORCE_BUILD", "1") };
    let base_id = ensure_base_image_id(client, environment, app).await?;
    let dict_key = derived_image_dict_key(AgentImageKind::ClaudeCode, &base_id);
    let builder = AgentImageBuilder::from_id(base_id.as_str()).with_claude_code()?;
    let image = builder.build(client, app, None).await?;
    set_image_id(client, environment, &dict_key, image.id()?).await?;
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
    let dict_key = derived_image_dict_key(AgentImageKind::Gemini, &base_id);
    let builder = AgentImageBuilder::from_id(base_id.as_str()).with_gemini()?;
    let image = builder.build(client, app, None).await?;
    set_image_id(client, environment, &dict_key, image.id()?).await?;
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
    let dict_key = derived_image_dict_key(AgentImageKind::Opencode, &base_id);
    let builder = AgentImageBuilder::from_id(base_id.as_str()).with_opencode()?;
    let image = builder.build(client, app, None).await?;
    set_image_id(client, environment, &dict_key, image.id()?).await?;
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
    if use_latest {
        let config = resolve_base_image_config(BaseImageOptions::default());
        if let Some(image) =
            get_stored_image_by_key(client, environment, &config.dict_key()).await?
        {
            return Ok(image);
        }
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
    if use_latest {
        let base_id = ensure_base_image_id(client, environment, app).await?;
        let dict_key = derived_image_dict_key(AgentImageKind::Codex, &base_id);
        if let Some(image) = get_stored_image_by_key(client, environment, &dict_key).await? {
            return Ok(image);
        }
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
    if use_latest {
        let base_id = ensure_base_image_id(client, environment, app).await?;
        let dict_key = derived_image_dict_key(AgentImageKind::ClaudeCode, &base_id);
        if let Some(image) = get_stored_image_by_key(client, environment, &dict_key).await? {
            return Ok(image);
        }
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
    if use_latest {
        let base_id = ensure_base_image_id(client, environment, app).await?;
        let dict_key = derived_image_dict_key(AgentImageKind::Gemini, &base_id);
        if let Some(image) = get_stored_image_by_key(client, environment, &dict_key).await? {
            return Ok(image);
        }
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
    if use_latest {
        let base_id = ensure_base_image_id(client, environment, app).await?;
        let dict_key = derived_image_dict_key(AgentImageKind::Opencode, &base_id);
        if let Some(image) = get_stored_image_by_key(client, environment, &dict_key).await? {
            return Ok(image);
        }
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

#[derive(Debug, Clone)]
struct BaseImageConfig {
    apt_packages: Vec<String>,
    env: Vec<(String, String)>,
    languages: Vec<String>,
    workdir: String,
    cache_key: String,
}

impl BaseImageConfig {
    fn dict_key(&self) -> String {
        format!("{}:{}", AgentImageKind::Base.key(), self.cache_key)
    }
}

fn resolve_base_image_config(options: BaseImageOptions) -> BaseImageConfig {
    let mut apt_packages = options
        .apt_packages
        .unwrap_or_else(|| DEFAULT_APT_PACKAGES.iter().map(|s| s.to_string()).collect());
    normalize_list(&mut apt_packages);
    let mut languages = options.languages.unwrap_or_else(|| {
        DEFAULT_LANGUAGE_RUNTIMES
            .iter()
            .map(|s| s.to_string())
            .collect()
    });
    normalize_list(&mut languages);
    let workdir = options
        .workdir
        .unwrap_or_else(|| DEFAULT_WORKDIR.to_string());
    let env_map = options.env.unwrap_or_else(default_env_map);
    let mut env = env_map.into_iter().collect::<Vec<_>>();
    env.sort_by(|(left, _), (right, _)| left.cmp(right));
    let cache_key = base_image_cache_key(&apt_packages, &env, &languages, &workdir);

    BaseImageConfig {
        apt_packages,
        env,
        languages,
        workdir,
        cache_key,
    }
}

fn normalize_list(values: &mut Vec<String>) {
    values.sort();
    values.dedup();
}

fn base_image_cache_key(
    apt_packages: &[String],
    env: &[(String, String)],
    languages: &[String],
    workdir: &str,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(BASE_IMAGE_CACHE_VERSION.as_bytes());
    hasher.update(b"\nbase_tag=");
    hasher.update(DEFAULT_BASE_IMAGE_TAG.as_bytes());
    hasher.update(b"\napt=");
    for package in apt_packages {
        hasher.update(package.as_bytes());
        hasher.update(b",");
    }
    hasher.update(b"\nenv=");
    for (key, value) in env {
        hasher.update(key.as_bytes());
        hasher.update(b"=");
        hasher.update(value.as_bytes());
        hasher.update(b",");
    }
    hasher.update(b"\nlanguages=");
    for language in languages {
        hasher.update(language.as_bytes());
        hasher.update(b",");
    }
    hasher.update(b"\nworkdir=");
    hasher.update(workdir.as_bytes());
    hex_encode(&hasher.finalize())
}

fn derived_image_dict_key(kind: AgentImageKind, base_id: &str) -> String {
    format!("{}:{}", kind.key(), base_id)
}

fn hex_encode(digest: &[u8]) -> String {
    const LUT: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push(LUT[(byte >> 4) as usize] as char);
        out.push(LUT[(byte & 0x0f) as usize] as char);
    }
    out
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
        "bun" => Some(BUN_RUNTIME_COMMANDS),
        _ => None,
    }
}

async fn ensure_base_image_id(
    client: &mut ModalClient,
    environment: &str,
    app: &App,
) -> Result<String> {
    let config = resolve_base_image_config(BaseImageOptions::default());
    if let Some(image) = get_stored_image_by_key(client, environment, &config.dict_key()).await? {
        return Ok(image.id()?.to_string());
    }
    let image = build_base_image(client, environment, app, BaseImageOptions::default()).await?;
    Ok(image.id()?.to_string())
}

async fn get_base_image_id_for_config(
    client: &mut ModalClient,
    environment: &str,
) -> Result<Option<String>> {
    let config = resolve_base_image_config(BaseImageOptions::default());
    get_image_id(client, environment, &config.dict_key()).await
}

async fn get_stored_image_by_key(
    client: &mut ModalClient,
    environment: &str,
    key: &str,
) -> Result<Option<Image>> {
    let Some(id) = get_image_id(client, environment, key).await? else {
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
