use std::path::Path;

use serde::Deserialize;

use crate::cli::{CreateArgs, SourceStrategy};

/// Top-level config deserialized from `.agents/asi/config.toml`.
#[derive(Debug, Default, Deserialize)]
pub struct AsiConfig {
    #[serde(default)]
    pub sandbox: SandboxConfig,
}

#[derive(Debug, Default, Deserialize)]
pub struct SandboxConfig {
    pub image_id: Option<String>,
    pub app_name: Option<String>,
    pub environment: Option<String>,
    pub workdir: Option<String>,
    pub timeout: Option<u32>,
    pub idle_timeout: Option<u32>,
    pub source: Option<SourceStrategy>,
    pub include_local_changes: Option<bool>,
    #[serde(default)]
    pub agents: Option<AgentsConfig>,
}

#[derive(Debug, Default, Deserialize)]
pub struct AgentsConfig {
    pub codex: Option<AgentConfig>,
    pub claude: Option<AgentConfig>,
}

#[derive(Debug, Default, Deserialize)]
pub struct AgentConfig {
    pub count: Option<usize>,
}

/// Load config from the given path. Returns `AsiConfig::default()` when the
/// file does not exist; returns an error only on parse failures.
pub fn load_config(path: &Path) -> anyhow::Result<AsiConfig> {
    match std::fs::read_to_string(path) {
        Ok(contents) => {
            let config: AsiConfig = toml::from_str(&contents)?;
            Ok(config)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(AsiConfig::default()),
        Err(e) => Err(e.into()),
    }
}

/// Resolved configuration after merging CLI flags, config file, and defaults.
/// Precedence: CLI > config > hardcoded default.
pub struct ResolvedConfig {
    pub image_id: Option<String>,
    pub app_name: String,
    pub environment: String,
    pub workdir: String,
    pub timeout: u32,
    pub idle_timeout: u32,
    pub source: SourceStrategy,
    pub include_local_changes: bool,
    pub codex_count: usize,
    pub claude_count: usize,
}

impl ResolvedConfig {
    pub fn from_cli_and_config(args: &CreateArgs, cfg: &AsiConfig) -> Self {
        let sc = &cfg.sandbox;
        Self {
            image_id: match &args.image {
                Some(image) => Some(image.clone()),
                None => sc.image_id.clone(),
            },
            app_name: sc.app_name.clone().unwrap_or_else(|| "asi".to_string()),
            environment: sc.environment.clone().unwrap_or_else(|| "main".to_string()),
            workdir: sc.workdir.clone().unwrap_or_else(|| "/workdir".to_string()),
            timeout: sc.timeout.unwrap_or(86400),
            idle_timeout: sc.idle_timeout.unwrap_or(86400),
            source: args
                .source
                .or(sc.source)
                .unwrap_or(SourceStrategy::GitClone),
            include_local_changes: if args.no_local_changes {
                false
            } else {
                sc.include_local_changes.unwrap_or(true)
            },
            codex_count: args
                .codex
                .or_else(|| sc.agents.as_ref()?.codex.as_ref()?.count)
                .unwrap_or(0),
            claude_count: args
                .claude
                .or_else(|| sc.agents.as_ref()?.claude.as_ref()?.count)
                .unwrap_or(0),
        }
    }
}
