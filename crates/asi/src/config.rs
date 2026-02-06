use std::collections::HashMap;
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
    pub encrypted_ports: Option<Vec<u32>>,
    pub unencrypted_ports: Option<Vec<u32>>,
    pub env: Option<HashMap<String, String>>,
    pub secrets: Option<Vec<String>>,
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
    pub extra_encrypted_ports: Vec<u32>,
    pub extra_unencrypted_ports: Vec<u32>,
    pub extra_env: HashMap<String, String>,
    pub extra_secrets: Vec<String>,
}

impl ResolvedConfig {
    pub fn from_cli_and_config(args: &CreateArgs, cfg: &AsiConfig) -> Self {
        let sc = &cfg.sandbox;

        // Merge encrypted ports: config first, then CLI on top, deduplicated.
        let mut encrypted_ports: Vec<u32> = sc.encrypted_ports.clone().unwrap_or_default();
        encrypted_ports.extend(&args.encrypted_ports);
        encrypted_ports.sort();
        encrypted_ports.dedup();

        // Merge unencrypted ports: config first, then CLI on top, deduplicated.
        let mut unencrypted_ports: Vec<u32> = sc.unencrypted_ports.clone().unwrap_or_default();
        unencrypted_ports.extend(&args.unencrypted_ports);
        unencrypted_ports.sort();
        unencrypted_ports.dedup();

        // Merge env vars: config first, then CLI overwrites (CLI > config).
        let mut env: HashMap<String, String> = sc.env.clone().unwrap_or_default();
        for entry in &args.extra_env {
            if let Some((key, value)) = entry.split_once('=') {
                env.insert(key.to_string(), value.to_string());
            }
        }

        // Merge secrets: config first, then CLI on top, deduplicated.
        let mut secrets: Vec<String> = sc.secrets.clone().unwrap_or_default();
        secrets.extend(args.extra_secrets.clone());
        secrets.sort();
        secrets.dedup();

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
            extra_encrypted_ports: encrypted_ports,
            extra_unencrypted_ports: unencrypted_ports,
            extra_env: env,
            extra_secrets: secrets,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::CreateArgs;
    use std::path::PathBuf;

    fn default_create_args() -> CreateArgs {
        CreateArgs {
            codex: None,
            claude: None,
            source: None,
            no_local_changes: false,
            image: None,
            config: PathBuf::from(".agents/asi/config.toml"),
            encrypted_ports: vec![],
            unencrypted_ports: vec![],
            extra_env: vec![],
            extra_secrets: vec![],
        }
    }

    #[test]
    fn merge_ports_deduplicates() {
        let mut args = default_create_args();
        args.encrypted_ports = vec![9090, 3000, 9090];
        args.unencrypted_ports = vec![22, 8443];

        let mut cfg = AsiConfig::default();
        cfg.sandbox.encrypted_ports = Some(vec![3000, 9091]);
        cfg.sandbox.unencrypted_ports = Some(vec![22]);

        let resolved = ResolvedConfig::from_cli_and_config(&args, &cfg);
        assert_eq!(resolved.extra_encrypted_ports, vec![3000, 9090, 9091]);
        assert_eq!(resolved.extra_unencrypted_ports, vec![22, 8443]);
    }

    #[test]
    fn merge_env_cli_overrides_config() {
        let mut args = default_create_args();
        args.extra_env = vec!["FOO=from-cli".to_string(), "BAR=baz".to_string()];

        let mut cfg = AsiConfig::default();
        cfg.sandbox.env = Some(HashMap::from_iter([
            ("FOO".to_string(), "from-config".to_string()),
            ("OTHER".to_string(), "value".to_string()),
        ]));

        let resolved = ResolvedConfig::from_cli_and_config(&args, &cfg);
        assert_eq!(resolved.extra_env.get("FOO").unwrap(), "from-cli");
        assert_eq!(resolved.extra_env.get("BAR").unwrap(), "baz");
        assert_eq!(resolved.extra_env.get("OTHER").unwrap(), "value");
    }

    #[test]
    fn merge_secrets_deduplicates() {
        let mut args = default_create_args();
        args.extra_secrets = vec!["my-secret".to_string(), "another".to_string()];

        let mut cfg = AsiConfig::default();
        cfg.sandbox.secrets = Some(vec!["my-secret".to_string(), "third".to_string()]);

        let resolved = ResolvedConfig::from_cli_and_config(&args, &cfg);
        assert_eq!(
            resolved.extra_secrets,
            vec!["another", "my-secret", "third"]
        );
    }

    #[test]
    fn defaults_when_no_extras() {
        let args = default_create_args();
        let cfg = AsiConfig::default();
        let resolved = ResolvedConfig::from_cli_and_config(&args, &cfg);
        assert!(resolved.extra_encrypted_ports.is_empty());
        assert!(resolved.extra_unencrypted_ports.is_empty());
        assert!(resolved.extra_env.is_empty());
        assert!(resolved.extra_secrets.is_empty());
    }

    #[test]
    fn env_split_on_first_equals() {
        let mut args = default_create_args();
        args.extra_env = vec!["KEY=VALUE=WITH=EQUALS".to_string()];

        let cfg = AsiConfig::default();
        let resolved = ResolvedConfig::from_cli_and_config(&args, &cfg);
        assert_eq!(resolved.extra_env.get("KEY").unwrap(), "VALUE=WITH=EQUALS");
    }
}
