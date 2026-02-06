use std::collections::HashMap;

use modal_rs::{
    App, DictCreateOptions, Image, ModalClient, Sandbox, SandboxListOptions, SandboxOptions,
    SecretFromNameOptions, Volume, VolumeFromNameOptions, VolumeFsVersion,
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

/// Result of creating a single sandbox, including metadata for display.
pub struct SandboxCreationResult {
    pub sandbox: Sandbox,
    pub name: String,
    pub kind: SandboxKind,
    pub volume_name: String,
}

/// Derive the project slug from the current working directory.
///
/// Returns the lowercased last component of CWD, sanitized to match Modal's
/// sandbox naming rules (`^[a-zA-Z0-9-_.]+$`, max 64 chars). Characters that
/// do not match the allowed set are stripped.
pub fn project_slug() -> anyhow::Result<String> {
    let cwd = std::env::current_dir()?;
    let raw = cwd
        .components()
        .next_back()
        .ok_or_else(|| anyhow::anyhow!("Current directory has no final component"))?
        .as_os_str()
        .to_string_lossy()
        .to_ascii_lowercase();
    Ok(sanitize_name(&raw))
}

/// Sanitize a string to match Modal's sandbox naming rules:
/// only `[a-zA-Z0-9-_.]`, max 64 chars.
fn sanitize_name(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.')
        .take(64)
        .collect()
}

/// Parse the numeric index suffix from a sandbox name with the given prefix.
///
/// For a prefix `asi-myproj-codex-`, the name `asi-myproj-codex-3` yields `Some(3)`.
pub fn parse_sandbox_index(name: &str, prefix: &str) -> Option<usize> {
    name.strip_prefix(prefix)?.parse::<usize>().ok()
}

/// Query Modal for existing sandboxes and determine the next available index
/// for the given `(project, agent_label)` pair.
pub async fn next_sandbox_index(
    client: &mut ModalClient,
    app: &App,
    project: &str,
    agent_label: &str,
) -> anyhow::Result<usize> {
    let sandboxes = client
        .sandboxes()
        .list(SandboxListOptions {
            app_id: Some(app.id.clone()),
            ..Default::default()
        })
        .await?;
    let prefix = format!("asi-{}-{}-", project, agent_label);
    let max_index = sandboxes
        .iter()
        .filter_map(|info| info.name.as_deref())
        .filter_map(|name| parse_sandbox_index(name, &prefix))
        .max();
    Ok(max_index.map_or(0, |m| m + 1))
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
) -> anyhow::Result<(Volume, String)> {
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
    Ok((workdir_volume, workdir_volume_name))
}

async fn create_claude_code_sandbox(
    client: &mut ModalClient,
    app: &App,
    image: Option<&Image>,
    resolved: &ResolvedConfig,
    name: &str,
) -> anyhow::Result<(Sandbox, String)> {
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
    let (workdir_volume, volume_name) = create_workdir_volume(client, app, "claude").await?;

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
    Ok((sandbox, volume_name))
}

async fn create_codex_sandbox(
    client: &mut ModalClient,
    app: &App,
    image: Option<&Image>,
    resolved: &ResolvedConfig,
    name: &str,
) -> anyhow::Result<(Sandbox, String)> {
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
    let (workdir_volume, volume_name) = create_workdir_volume(client, app, "codex").await?;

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
    Ok((sandbox, volume_name))
}

async fn create_sandbox(
    kind: SandboxKind,
    client: &mut ModalClient,
    app: &App,
    image: Option<&Image>,
    resolved: &ResolvedConfig,
    name: &str,
) -> anyhow::Result<(Sandbox, String)> {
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
    project: &str,
) -> anyhow::Result<Vec<SandboxCreationResult>> {
    // Determine starting indices for each agent type by querying existing sandboxes.
    let mut start_indices: HashMap<&str, usize> = HashMap::new();
    for &(kind, count) in batches {
        if count > 0 {
            let label = kind.label();
            let idx = next_sandbox_index(client, app, project, label).await?;
            start_indices.insert(label, idx);
        }
    }

    let futs: Vec<_> = batches
        .iter()
        .flat_map(|&(kind, count)| {
            let client = &*client;
            let start = start_indices.get(kind.label()).copied().unwrap_or(0);
            (0..count).map(move |i| {
                let mut client = client.clone();
                let app = app.clone();
                let image = image.cloned();
                let name = format!("asi-{}-{}-{}", project, kind.label(), start + i);
                async move {
                    let (sandbox, volume_name) =
                        create_sandbox(kind, &mut client, &app, image.as_ref(), resolved, &name)
                            .await?;
                    Ok(SandboxCreationResult {
                        sandbox,
                        name,
                        kind,
                        volume_name,
                    })
                }
            })
        })
        .collect();
    let results = futures_util::future::join_all(futs).await;
    results.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_project_slug_sanitizes() {
        assert_eq!(sanitize_name("my-app"), "my-app");
        assert_eq!(sanitize_name("My App!@#"), "MyApp");
        assert_eq!(sanitize_name("hello_world.v2"), "hello_world.v2");
        assert_eq!(sanitize_name("a/b/c"), "abc");
        assert_eq!(sanitize_name("spaces  here"), "spaceshere");
    }

    #[test]
    fn test_sanitize_name_max_length() {
        let long = "a".repeat(100);
        let result = sanitize_name(&long);
        assert_eq!(result.len(), 64);
    }

    #[test]
    fn test_sanitize_name_empty_after_filter() {
        assert_eq!(sanitize_name("!!!"), "");
    }

    #[test]
    fn test_parse_sandbox_index_valid() {
        let prefix = "asi-myproj-codex-";
        assert_eq!(parse_sandbox_index("asi-myproj-codex-0", prefix), Some(0));
        assert_eq!(parse_sandbox_index("asi-myproj-codex-5", prefix), Some(5));
        assert_eq!(parse_sandbox_index("asi-myproj-codex-42", prefix), Some(42));
    }

    #[test]
    fn test_parse_sandbox_index_invalid() {
        let prefix = "asi-myproj-codex-";
        assert_eq!(parse_sandbox_index("asi-myproj-codex-", prefix), None);
        assert_eq!(parse_sandbox_index("asi-myproj-codex-abc", prefix), None);
        assert_eq!(parse_sandbox_index("asi-otherproj-codex-0", prefix), None);
        assert_eq!(parse_sandbox_index("unrelated-name", prefix), None);
    }

    #[test]
    fn test_parse_sandbox_index_no_prefix_match() {
        let prefix = "asi-myproj-claude-";
        assert_eq!(parse_sandbox_index("asi-myproj-codex-0", prefix), None);
    }

    #[test]
    fn test_name_generation_with_start_index() {
        let project = "myproj";
        let label = "codex";
        let start = 3;
        let names: Vec<String> = (0..3)
            .map(|i| format!("asi-{}-{}-{}", project, label, start + i))
            .collect();
        assert_eq!(
            names,
            vec![
                "asi-myproj-codex-3",
                "asi-myproj-codex-4",
                "asi-myproj-codex-5",
            ]
        );
    }

    #[test]
    fn test_name_generation_starts_at_zero() {
        let project = "app";
        let label = "claude";
        let start = 0;
        let names: Vec<String> = (0..2)
            .map(|i| format!("asi-{}-{}-{}", project, label, start + i))
            .collect();
        assert_eq!(names, vec!["asi-app-claude-0", "asi-app-claude-1"]);
    }
}
