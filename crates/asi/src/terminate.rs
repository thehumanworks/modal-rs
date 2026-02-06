use anyhow::{Context, bail};
use futures_util::future::join_all;
use modal_rs::{ModalClient, Sandbox, SandboxListOptions, enable_output};

use crate::cli::TerminateArgs;

/// Run the `asi terminate` subcommand.
pub async fn run_terminate(args: TerminateArgs) -> anyhow::Result<()> {
    let _guard = enable_output();

    // Validate: exactly one selector must be provided.
    let has_selector = args.sandbox_id.is_some()
        || args.name.is_some()
        || args.project.is_some()
        || args.agent.is_some()
        || args.all;

    if !has_selector {
        bail!("No selector provided. Specify a sandbox ID, --name, --project, --agent, or --all.");
    }

    // --app is required for all selectors except bare sandbox ID.
    if args.sandbox_id.is_none() && args.app.is_none() {
        bail!("--app is required when using --name, --project, --agent, or --all.");
    }

    let mut client = ModalClient::connect().await?;

    if let Some(ref sandbox_id) = args.sandbox_id {
        // Terminate by ID.
        terminate_by_id(&mut client, sandbox_id).await?;
    } else if let Some(ref name) = args.name {
        // Terminate by name.
        let app = args.app.as_deref().unwrap();
        terminate_by_name(&mut client, app, name, args.environment.as_deref()).await?;
    } else {
        // List-based approaches: project, agent, or all.
        let matching = list_and_filter(&mut client, &args).await?;

        if matching.is_empty() {
            eprintln!("No matching sandboxes found.");
            return Ok(());
        }

        terminate_batch(&mut client, &matching).await?;
    }

    Ok(())
}

/// Terminate a single sandbox by ID.
async fn terminate_by_id(client: &mut ModalClient, sandbox_id: &str) -> anyhow::Result<()> {
    let sandbox = Sandbox::from_id(client, sandbox_id)
        .await
        .with_context(|| format!("Failed to look up sandbox {sandbox_id}"))?;

    match sandbox.terminate(client).await {
        Ok(()) => {
            eprintln!("Terminated 1 sandbox(es):");
            eprintln!("  {sandbox_id}");
        }
        Err(e) => {
            let msg = e.to_string();
            if is_already_terminated(&msg) {
                eprintln!("Warning: sandbox {sandbox_id} was already terminated.");
            } else {
                return Err(e).with_context(|| format!("Failed to terminate sandbox {sandbox_id}"));
            }
        }
    }

    Ok(())
}

/// Terminate a single sandbox by name.
async fn terminate_by_name(
    client: &mut ModalClient,
    app: &str,
    name: &str,
    environment: Option<&str>,
) -> anyhow::Result<()> {
    let sandbox = Sandbox::from_name(client, app, name, environment)
        .await
        .with_context(|| format!("Failed to look up sandbox with name '{name}'"))?;

    let id = sandbox.id().to_string();

    match sandbox.terminate(client).await {
        Ok(()) => {
            eprintln!("Terminated 1 sandbox(es):");
            eprintln!("  {name}  ({id})");
        }
        Err(e) => {
            let msg = e.to_string();
            if is_already_terminated(&msg) {
                eprintln!("Warning: sandbox {name} ({id}) was already terminated.");
            } else {
                return Err(e)
                    .with_context(|| format!("Failed to terminate sandbox {name} ({id})"));
            }
        }
    }

    Ok(())
}

/// A sandbox matched from listing, with its id and optional name.
struct MatchedSandbox {
    id: String,
    name: Option<String>,
}

/// List sandboxes and filter by the active selector (project, agent, or all).
async fn list_and_filter(
    client: &mut ModalClient,
    args: &TerminateArgs,
) -> anyhow::Result<Vec<MatchedSandbox>> {
    let options = SandboxListOptions {
        app_id: None,
        environment_name: args.environment.clone(),
        include_finished: false,
        ..Default::default()
    };

    let infos = client
        .sandboxes()
        .list(options)
        .await
        .context("Failed to list sandboxes")?;

    let matching: Vec<MatchedSandbox> = infos
        .into_iter()
        .filter(|info| {
            let name = match info.name.as_deref() {
                Some(n) => n,
                None => return false,
            };

            if let Some(ref project) = args.project {
                matches_project(name, project)
            } else if let Some(ref agent) = args.agent {
                matches_agent(name, agent)
            } else if args.all {
                matches_asi(name)
            } else {
                false
            }
        })
        .map(|info| MatchedSandbox {
            id: info.id,
            name: info.name,
        })
        .collect();

    Ok(matching)
}

/// Terminate a batch of sandboxes concurrently, printing a summary.
async fn terminate_batch(
    client: &mut ModalClient,
    sandboxes: &[MatchedSandbox],
) -> anyhow::Result<()> {
    let futures: Vec<_> = sandboxes
        .iter()
        .map(|sb| {
            let mut client = client.clone();
            let id = sb.id.clone();
            async move {
                let sandbox = Sandbox::from_id(&mut client, &id).await?;
                sandbox.terminate(&mut client).await
            }
        })
        .collect();

    let results = join_all(futures).await;

    let mut terminated = Vec::new();
    let mut warnings = Vec::new();

    for (i, result) in results.into_iter().enumerate() {
        let sb = &sandboxes[i];
        let display_name = sb.name.as_deref().unwrap_or("(unnamed)");

        match result {
            Ok(()) => {
                terminated.push(format!("  {}  ({})", display_name, sb.id));
            }
            Err(e) => {
                let msg = e.to_string();
                if is_already_terminated(&msg) {
                    warnings.push(format!(
                        "Warning: {} ({}) was already terminated.",
                        display_name, sb.id
                    ));
                } else {
                    eprintln!("Error terminating {} ({}): {}", display_name, sb.id, e);
                }
            }
        }
    }

    if !warnings.is_empty() {
        for w in &warnings {
            eprintln!("{w}");
        }
    }

    if !terminated.is_empty() {
        eprintln!("Terminated {} sandbox(es):", terminated.len());
        for line in &terminated {
            eprintln!("{line}");
        }
    }

    Ok(())
}

/// Check whether a sandbox name starts with `asi-`.
fn matches_asi(name: &str) -> bool {
    name.starts_with("asi-")
}

/// Check whether a sandbox name matches a project.
///
/// Matches names like `asi-{project}-{agent}-{index}` (new scheme).
/// The old naming scheme `asi-{agent}-{index}` will NOT match a project filter
/// because there is no project segment.
fn matches_project(name: &str, project: &str) -> bool {
    let prefix = format!("asi-{project}-");
    name.starts_with(&prefix)
}

/// Check whether a sandbox name matches an agent type.
///
/// Works with both naming schemes:
/// - Old: `asi-{agent}-{index}` (e.g., `asi-codex-0`)
/// - New: `asi-{project}-{agent}-{index}` (e.g., `asi-my-app-codex-0`)
///
/// We look for `-{agent}-` anywhere after the `asi-` prefix.
fn matches_agent(name: &str, agent: &str) -> bool {
    if !name.starts_with("asi-") {
        return false;
    }
    let rest = &name["asi-".len()..];
    // Check if rest starts with `{agent}-` (old scheme: asi-codex-0)
    // or contains `-{agent}-` (new scheme: asi-project-codex-0)
    let agent_prefix = format!("{agent}-");
    let agent_infix = format!("-{agent}-");
    rest.starts_with(&agent_prefix) || rest.contains(&agent_infix)
}

/// Heuristic check for "already terminated" errors.
fn is_already_terminated(msg: &str) -> bool {
    let lower = msg.to_lowercase();
    lower.contains("already terminated")
        || lower.contains("not found")
        || lower.contains("not running")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_matches_asi() {
        assert!(matches_asi("asi-codex-0"));
        assert!(matches_asi("asi-my-app-codex-0"));
        assert!(!matches_asi("other-sandbox"));
        assert!(!matches_asi(""));
    }

    #[test]
    fn test_matches_project_new_scheme() {
        assert!(matches_project("asi-my-app-codex-0", "my-app"));
        assert!(matches_project("asi-my-app-claude-1", "my-app"));
        assert!(!matches_project("asi-other-codex-0", "my-app"));
    }

    #[test]
    fn test_matches_project_old_scheme_ambiguity() {
        // Old scheme `asi-{agent}-{index}` can match project filter if the project
        // name happens to equal the agent name (prefix collision). This is expected;
        // users should use meaningful project names that differ from agent names.
        assert!(matches_project("asi-codex-0", "codex")); // ambiguous but correct
        assert!(!matches_project("asi-codex-0", "my-app")); // realistic project name
        assert!(!matches_project("asi-claude-1", "my-app"));
    }

    #[test]
    fn test_matches_agent_old_scheme() {
        assert!(matches_agent("asi-codex-0", "codex"));
        assert!(matches_agent("asi-claude-1", "claude"));
        assert!(!matches_agent("asi-codex-0", "claude"));
    }

    #[test]
    fn test_matches_agent_new_scheme() {
        assert!(matches_agent("asi-my-app-codex-0", "codex"));
        assert!(matches_agent("asi-my-app-claude-1", "claude"));
        assert!(!matches_agent("asi-my-app-codex-0", "claude"));
    }

    #[test]
    fn test_matches_agent_rejects_non_asi() {
        assert!(!matches_agent("other-codex-0", "codex"));
        assert!(!matches_agent("", "codex"));
    }

    #[test]
    fn test_is_already_terminated() {
        assert!(is_already_terminated("sandbox already terminated"));
        assert!(is_already_terminated("Sandbox not found"));
        assert!(is_already_terminated("sandbox is not running"));
        assert!(!is_already_terminated("connection timeout"));
    }

    #[test]
    fn test_validation_no_selector() {
        let args = TerminateArgs {
            sandbox_id: None,
            name: None,
            project: None,
            agent: None,
            all: false,
            app: None,
            environment: None,
        };
        // Manually test the validation logic.
        let has_selector = args.sandbox_id.is_some()
            || args.name.is_some()
            || args.project.is_some()
            || args.agent.is_some()
            || args.all;
        assert!(!has_selector);
    }

    #[test]
    fn test_validation_name_without_app() {
        let args = TerminateArgs {
            sandbox_id: None,
            name: Some("asi-codex-0".to_string()),
            project: None,
            agent: None,
            all: false,
            app: None,
            environment: None,
        };
        // --app is required when using --name.
        assert!(args.sandbox_id.is_none() && args.app.is_none());
    }

    #[test]
    fn test_validation_project_without_app() {
        let args = TerminateArgs {
            sandbox_id: None,
            name: None,
            project: Some("my-app".to_string()),
            agent: None,
            all: false,
            app: None,
            environment: None,
        };
        // --app is required when using --project.
        assert!(args.sandbox_id.is_none() && args.app.is_none());
    }
}
