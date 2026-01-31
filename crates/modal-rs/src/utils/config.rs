use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

const DEFAULT_SERVER_URL: &str = "https://api.modal.com";

/// Resolved Modal configuration.
///
/// This is derived from:
/// - `~/.modal.toml` (or `MODAL_CONFIG_PATH`)
/// - profile selection via `MODAL_PROFILE` or `active = true`
/// - environment variable overrides (take precedence)
#[derive(Debug, Clone)]
pub struct ModalConfig {
    /// The selected profile name (TOML table name).
    pub profile: String,
    /// Modal server URL (e.g. `https://api.modal.com`).
    pub server_url: String,
    /// Modal token id.
    pub token_id: String,
    /// Modal token secret.
    pub token_secret: String,
    /// Default environment name (if present in config).
    pub environment: Option<String>,
    /// Image builder version (if present in config).
    pub image_builder_version: Option<String>,
    /// Log level hint from config/env.
    pub loglevel: Option<String>,
    /// Whether to connect to the task command router without TLS.
    pub task_command_router_insecure: bool,
}

/// Profile entry in the Modal config file.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct ModalProfile {
    #[serde(alias = "tokenId", skip_serializing_if = "Option::is_none")]
    pub token_id: Option<String>,
    #[serde(alias = "tokenSecret", skip_serializing_if = "Option::is_none")]
    pub token_secret: Option<String>,
    #[serde(alias = "serverUrl", skip_serializing_if = "Option::is_none")]
    pub server_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,
    #[serde(alias = "imageBuilderVersion", skip_serializing_if = "Option::is_none")]
    pub image_builder_version: Option<String>,
    #[serde(alias = "logLevel", skip_serializing_if = "Option::is_none")]
    pub loglevel: Option<String>,
    #[serde(
        alias = "taskCommandRouterInsecure",
        skip_serializing_if = "Option::is_none"
    )]
    pub task_command_router_insecure: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
}

/// Read and resolve Modal configuration.
///
/// Parity goals (Go/JS):
/// - `MODAL_CONFIG_PATH` override
/// - `MODAL_PROFILE` selection; otherwise first profile with `active = true`
/// - env var overrides: `MODAL_SERVER_URL`, `MODAL_TOKEN_ID`, `MODAL_TOKEN_SECRET`,
///   `MODAL_ENVIRONMENT`, `MODAL_IMAGE_BUILDER_VERSION`, `MODAL_LOGLEVEL`
/// - JS-only: `task_command_router_insecure` + `MODAL_TASK_COMMAND_ROUTER_INSECURE`
pub fn read_modal_config() -> Result<ModalConfig> {
    let path = resolve_config_path()?;
    let content = std::fs::read_to_string(&path).map_err(|err| {
        Error::Config(format!(
            "failed to read Modal config at {}: {}",
            path.display(),
            err
        ))
    })?;

    let profiles = parse_profiles(&content)?;
    if profiles.is_empty() {
        return Err(Error::Config(
            "No profiles found in .modal.toml".to_string(),
        ));
    }

    let requested_profile = env_string("MODAL_PROFILE");
    let selected = select_profile_name(&profiles, requested_profile.as_deref())?;
    let profile = profiles
        .iter()
        .find(|(name, _)| name == &selected)
        .map(|(_, profile)| profile.clone())
        .ok_or_else(|| {
            Error::Config(format!(
                "Profile '{}' not found in {}",
                selected,
                path.display()
            ))
        })?;

    let mut resolved = ModalConfig {
        profile: selected,
        server_url: profile
            .server_url
            .as_deref()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or(DEFAULT_SERVER_URL)
            .to_string(),
        token_id: profile
            .token_id
            .clone()
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| Error::Config("Missing token_id in Modal config".to_string()))?,
        token_secret: profile
            .token_secret
            .clone()
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| Error::Config("Missing token_secret in Modal config".to_string()))?,
        environment: profile.environment.clone().filter(|v| !v.trim().is_empty()),
        image_builder_version: profile
            .image_builder_version
            .clone()
            .filter(|v| !v.trim().is_empty()),
        loglevel: profile.loglevel.clone().filter(|v| !v.trim().is_empty()),
        task_command_router_insecure: profile.task_command_router_insecure.unwrap_or(false),
    };

    apply_env_overrides(&mut resolved)?;

    Ok(resolved)
}

fn resolve_config_path() -> Result<PathBuf> {
    if let Some(path) = env_string("MODAL_CONFIG_PATH") {
        return Ok(PathBuf::from(path));
    }

    let home = std::env::var("HOME")?;
    Ok(Path::new(&home).join(".modal.toml"))
}

fn parse_profiles(content: &str) -> Result<Vec<(String, ModalProfile)>> {
    let value: toml::Value = toml::from_str(content)?;
    let table = value
        .as_table()
        .ok_or_else(|| Error::Config("Modal config must be a top-level TOML table".to_string()))?;

    let mut profiles = Vec::new();
    for (profile_name, profile_value) in table.iter() {
        let profile: ModalProfile = profile_value.clone().try_into().map_err(|err| {
            Error::Config(format!(
                "Failed to parse profile '{}': {}",
                profile_name, err
            ))
        })?;
        profiles.push((profile_name.to_string(), profile));
    }

    Ok(profiles)
}

fn select_profile_name(
    profiles: &[(String, ModalProfile)],
    requested_profile: Option<&str>,
) -> Result<String> {
    if let Some(requested) = requested_profile {
        if profiles.iter().any(|(name, _)| name == requested) {
            return Ok(requested.to_string());
        }
        return Err(Error::Config(format!(
            "MODAL_PROFILE '{}' not found in config",
            requested
        )));
    }

    if let Some((name, _)) = profiles
        .iter()
        .find(|(_, profile)| profile.active.unwrap_or(false))
    {
        return Ok(name.clone());
    }

    // Fallback: first profile in the file.
    Ok(profiles
        .first()
        .map(|(name, _)| name.clone())
        .unwrap_or_else(|| "default".to_string()))
}

fn apply_env_overrides(config: &mut ModalConfig) -> Result<()> {
    if let Some(server_url) = env_string("MODAL_SERVER_URL") {
        config.server_url = server_url;
    }

    if let Some(token_id) = env_string("MODAL_TOKEN_ID") {
        config.token_id = token_id;
    }

    if let Some(token_secret) = env_string("MODAL_TOKEN_SECRET") {
        config.token_secret = token_secret;
    }

    if let Some(environment) = env_string("MODAL_ENVIRONMENT") {
        config.environment = Some(environment);
    }

    if let Some(image_builder_version) = env_string("MODAL_IMAGE_BUILDER_VERSION") {
        config.image_builder_version = Some(image_builder_version);
    }

    if let Some(loglevel) = env_string("MODAL_LOGLEVEL") {
        config.loglevel = Some(loglevel);
    }

    if let Some(insecure) = env_bool("MODAL_TASK_COMMAND_ROUTER_INSECURE")? {
        config.task_command_router_insecure = insecure;
    }

    Ok(())
}

fn env_string(key: &str) -> Option<String> {
    match std::env::var(key) {
        Ok(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        Err(_) => None,
    }
}

fn env_bool(key: &str) -> Result<Option<bool>> {
    let value = match std::env::var(key) {
        Ok(value) => value,
        Err(_) => return Ok(None),
    };

    let normalized = value.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return Ok(None);
    }

    match normalized.as_str() {
        "1" | "true" | "yes" | "on" => Ok(Some(true)),
        "0" | "false" | "no" | "off" => Ok(Some(false)),
        _ => Err(Error::Config(format!(
            "Invalid boolean value for {}: '{}'",
            key, value
        ))),
    }
}

/// Get the resolved config file path.
pub fn get_config_path() -> Result<PathBuf> {
    resolve_config_path()
}

/// List all profiles from the config file.
pub fn list_profiles() -> Result<Vec<(String, ModalProfile)>> {
    let path = resolve_config_path()?;
    let content = std::fs::read_to_string(&path).map_err(|err| {
        Error::Config(format!(
            "failed to read Modal config at {}: {}",
            path.display(),
            err
        ))
    })?;
    parse_profiles(&content)
}

/// Get the name of the currently active profile.
pub fn get_active_profile_name() -> Result<String> {
    let profiles = list_profiles()?;
    let requested_profile = env_string("MODAL_PROFILE");
    select_profile_name(&profiles, requested_profile.as_deref())
}

/// Activate a profile by setting `active = true` and deactivating others.
pub fn activate_profile(profile_name: &str) -> Result<()> {
    let path = resolve_config_path()?;
    let content = std::fs::read_to_string(&path).map_err(|err| {
        Error::Config(format!(
            "failed to read Modal config at {}: {}",
            path.display(),
            err
        ))
    })?;

    let mut profiles = parse_profiles(&content)?;

    if !profiles.iter().any(|(name, _)| name == profile_name) {
        return Err(Error::Config(format!(
            "Profile '{}' not found in config",
            profile_name
        )));
    }

    for (name, profile) in &mut profiles {
        profile.active = Some(name == profile_name);
    }

    write_profiles(&path, &profiles)
}

/// Set the default environment for the active profile.
pub fn set_default_environment(environment: &str) -> Result<()> {
    let path = resolve_config_path()?;
    let content = std::fs::read_to_string(&path).map_err(|err| {
        Error::Config(format!(
            "failed to read Modal config at {}: {}",
            path.display(),
            err
        ))
    })?;

    let mut profiles = parse_profiles(&content)?;
    let active_name = get_active_profile_name()?;

    for (name, profile) in &mut profiles {
        if name == &active_name {
            profile.environment = Some(environment.to_string());
            break;
        }
    }

    write_profiles(&path, &profiles)
}

fn write_profiles(path: &Path, profiles: &[(String, ModalProfile)]) -> Result<()> {
    let mut doc = toml::map::Map::new();
    for (name, profile) in profiles {
        let value = toml::Value::try_from(profile.clone()).map_err(|err| {
            Error::Config(format!("Failed to serialize profile '{}': {}", name, err))
        })?;
        doc.insert(name.clone(), value);
    }

    let content = toml::to_string_pretty(&toml::Value::Table(doc))
        .map_err(|err| Error::Config(format!("Failed to serialize config: {}", err)))?;

    std::fs::write(path, content).map_err(|err| {
        Error::Config(format!(
            "Failed to write config to {}: {}",
            path.display(),
            err
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::{ModalConfig, env_bool, parse_profiles, read_modal_config, select_profile_name};
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::{SystemTime, UNIX_EPOCH};

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn temp_dir(prefix: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("modal_rs_{prefix}_{nanos}"));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn write_config(dir: &std::path::Path, content: &str) -> std::path::PathBuf {
        let path = dir.join(".modal.toml");
        std::fs::write(&path, content).expect("write config");
        path
    }

    #[derive(Debug)]
    struct EnvSnapshot {
        saved: HashMap<String, Option<String>>,
    }

    impl EnvSnapshot {
        fn new(keys: &[&str]) -> Self {
            let mut saved = HashMap::new();
            for key in keys {
                let value = std::env::var(key).ok();
                saved.insert((*key).to_string(), value);
            }
            Self { saved }
        }

        fn set_var(&self, key: &str, value: &str) {
            unsafe { std::env::set_var(key, value) };
        }

        fn remove_var(&self, key: &str) {
            unsafe { std::env::remove_var(key) };
        }
    }

    impl Drop for EnvSnapshot {
        fn drop(&mut self) {
            for (key, value) in self.saved.iter() {
                match value {
                    Some(value) => unsafe { std::env::set_var(key, value) },
                    None => unsafe { std::env::remove_var(key) },
                }
            }
        }
    }

    #[test]
    fn selects_requested_profile() {
        let content = r#"
[default]
token_id = "id1"
token_secret = "secret1"

[other]
token_id = "id2"
token_secret = "secret2"
"#;
        let profiles = parse_profiles(content).expect("parse");
        let selected = select_profile_name(&profiles, Some("other")).expect("select");
        assert_eq!(selected, "other");
    }

    #[test]
    fn selects_first_active_profile_when_unset() {
        let content = r#"
[alpha]
token_id = "id1"
token_secret = "secret1"

[beta]
token_id = "id2"
token_secret = "secret2"
active = true
"#;
        let profiles = parse_profiles(content).expect("parse");
        let selected = select_profile_name(&profiles, None).expect("select");
        assert_eq!(selected, "beta");
    }

    #[test]
    fn env_bool_parsing_matches_common_spellings() {
        let _guard = ENV_LOCK.lock().unwrap();

        let env = EnvSnapshot::new(&["MODAL_TASK_COMMAND_ROUTER_INSECURE"]);

        env.set_var("MODAL_TASK_COMMAND_ROUTER_INSECURE", "true");
        assert_eq!(
            env_bool("MODAL_TASK_COMMAND_ROUTER_INSECURE").unwrap(),
            Some(true)
        );

        env.set_var("MODAL_TASK_COMMAND_ROUTER_INSECURE", "0");
        assert_eq!(
            env_bool("MODAL_TASK_COMMAND_ROUTER_INSECURE").unwrap(),
            Some(false)
        );

        env.remove_var("MODAL_TASK_COMMAND_ROUTER_INSECURE");
        assert_eq!(
            env_bool("MODAL_TASK_COMMAND_ROUTER_INSECURE").unwrap(),
            None
        );
    }

    #[test]
    fn read_modal_config_applies_env_overrides() {
        let _guard = ENV_LOCK.lock().unwrap();

        let env = EnvSnapshot::new(&[
            "HOME",
            "MODAL_CONFIG_PATH",
            "MODAL_PROFILE",
            "MODAL_SERVER_URL",
            "MODAL_TOKEN_ID",
            "MODAL_TOKEN_SECRET",
            "MODAL_ENVIRONMENT",
            "MODAL_IMAGE_BUILDER_VERSION",
            "MODAL_LOGLEVEL",
            "MODAL_TASK_COMMAND_ROUTER_INSECURE",
        ]);

        let dir = temp_dir("config_overrides");
        write_config(
            &dir,
            r#"
[default]
token_id = "id1"
token_secret = "secret1"
server_url = "https://api.modal.com"
environment = "main"
"#,
        );

        let home = dir.to_string_lossy().to_string();
        env.set_var("HOME", &home);

        env.remove_var("MODAL_CONFIG_PATH");
        env.remove_var("MODAL_PROFILE");
        env.remove_var("MODAL_SERVER_URL");
        env.remove_var("MODAL_TOKEN_ID");
        env.remove_var("MODAL_TOKEN_SECRET");
        env.remove_var("MODAL_ENVIRONMENT");
        env.remove_var("MODAL_IMAGE_BUILDER_VERSION");
        env.remove_var("MODAL_LOGLEVEL");
        env.remove_var("MODAL_TASK_COMMAND_ROUTER_INSECURE");

        env.set_var("MODAL_TOKEN_ID", "override_id");
        env.set_var("MODAL_ENVIRONMENT", "override_env");
        env.set_var("MODAL_TASK_COMMAND_ROUTER_INSECURE", "1");

        let config = read_modal_config().expect("config");
        assert_eq!(config.token_id, "override_id");
        assert_eq!(config.token_secret, "secret1");
        assert_eq!(config.environment.as_deref(), Some("override_env"));
        assert!(config.task_command_router_insecure);
    }

    #[test]
    fn modal_config_path_override_is_respected() {
        let _guard = ENV_LOCK.lock().unwrap();

        let env = EnvSnapshot::new(&[
            "HOME",
            "MODAL_CONFIG_PATH",
            "MODAL_PROFILE",
            "MODAL_TOKEN_ID",
            "MODAL_TOKEN_SECRET",
        ]);

        let dir = temp_dir("config_path_override");
        let path = dir.join("custom.toml");
        std::fs::write(
            &path,
            r#"
[default]
token_id = "id_custom"
token_secret = "secret_custom"
"#,
        )
        .expect("write config");

        let config_path = path.to_string_lossy().to_string();
        env.set_var("MODAL_CONFIG_PATH", &config_path);
        env.remove_var("MODAL_PROFILE");
        env.remove_var("MODAL_TOKEN_ID");
        env.remove_var("MODAL_TOKEN_SECRET");

        let config = read_modal_config().expect("config");
        assert_eq!(config.token_id, "id_custom");
        assert_eq!(config.token_secret, "secret_custom");
    }

    #[test]
    fn modal_config_is_debug_cloneable() {
        let cfg = ModalConfig {
            profile: "default".to_string(),
            server_url: "https://api.modal.com".to_string(),
            token_id: "id".to_string(),
            token_secret: "secret".to_string(),
            environment: None,
            image_builder_version: None,
            loglevel: None,
            task_command_router_insecure: false,
        };
        let cloned = cfg.clone();
        let _ = format!("{:?}", cloned);
    }
}
