use std::sync::Arc;

use chrono::Local;
use clap::Parser;
use modal_rs::{AppOptions, ModalClient, enable_output};

use asi::cli::{Cli, Command, CreateArgs, SourceStrategy};
use asi::config::{ResolvedConfig, load_config};
use asi::exec::{run_exec, run_stream};
use asi::git::detect_repo_state;
use asi::sandbox::{SandboxKind, create_many_sandboxes, project_slug};
use asi::source::{setup_sandbox_repo, upload_cwd_to_sandbox};

async fn run_create(args: CreateArgs) -> anyhow::Result<()> {
    let _guard = enable_output();

    // Load config file (missing file is fine, parse errors are fatal).
    let config = load_config(&args.config)?;
    let resolved = ResolvedConfig::from_cli_and_config(&args, &config);

    if resolved.codex_count == 0 && resolved.claude_count == 0 {
        eprintln!("Nothing to do: both --codex and --claude counts are 0.");
        eprintln!("Specify counts via CLI flags or .agents/asi/config.toml");
        return Ok(());
    }

    let cwd = std::env::current_dir()?;
    let project = project_slug()?;

    // Detect repo state once (shared across all sandboxes).
    let repo_state = if resolved.source == SourceStrategy::GitClone {
        detect_repo_state(&cwd, resolved.include_local_changes)
    } else {
        None
    };

    // Connect to Modal.
    let mut client = ModalClient::connect().await?;
    let app = client
        .get_or_create_app(
            &resolved.app_name,
            &resolved.environment,
            AppOptions::create_if_missing(),
        )
        .await?;
    let image = match &resolved.image_id {
        Some(id) => Some(client.images().from_id(id).await?),
        None => None,
    };

    // Build batch spec.
    let mut batches: Vec<(SandboxKind, usize)> = Vec::new();
    if resolved.codex_count > 0 {
        batches.push((SandboxKind::Codex, resolved.codex_count));
    }
    if resolved.claude_count > 0 {
        batches.push((SandboxKind::ClaudeCode, resolved.claude_count));
    }

    // Create all sandboxes concurrently.
    let results = create_many_sandboxes(
        &mut client,
        &app,
        image.as_ref(),
        &batches,
        &resolved,
        &project,
    )
    .await?;

    // Print IDs to stdout (machine consumption).
    for r in &results {
        println!("{}", r.sandbox.id());
    }

    // Print rich summary table to stderr.
    let expires = Local::now() + chrono::Duration::seconds(i64::from(resolved.timeout));
    let expires_str = expires.format("%Y-%m-%d %H:%M %Z").to_string();

    // Compute column widths.
    let hdr_project = "PROJECT";
    let hdr_agent = "AGENT";
    let hdr_name = "NAME";
    let hdr_id = "SANDBOX ID";
    let hdr_vol = "VOLUME";
    let hdr_exp = "EXPIRES";

    let w_project = results
        .iter()
        .map(|_| project.len())
        .chain(std::iter::once(hdr_project.len()))
        .max()
        .unwrap_or(0);
    let w_agent = results
        .iter()
        .map(|r| r.kind.label().len())
        .chain(std::iter::once(hdr_agent.len()))
        .max()
        .unwrap_or(0);
    let w_name = results
        .iter()
        .map(|r| r.name.len())
        .chain(std::iter::once(hdr_name.len()))
        .max()
        .unwrap_or(0);
    let w_id = results
        .iter()
        .map(|r| r.sandbox.id().len())
        .chain(std::iter::once(hdr_id.len()))
        .max()
        .unwrap_or(0);
    let w_vol = results
        .iter()
        .map(|r| r.volume_name.len())
        .chain(std::iter::once(hdr_vol.len()))
        .max()
        .unwrap_or(0);
    let w_exp = std::cmp::max(expires_str.len(), hdr_exp.len());

    eprintln!(
        "{:<w_project$}  {:<w_agent$}  {:<w_name$}  {:<w_id$}  {:<w_vol$}  {:<w_exp$}",
        hdr_project, hdr_agent, hdr_name, hdr_id, hdr_vol, hdr_exp,
    );

    for r in &results {
        eprintln!(
            "{:<w_project$}  {:<w_agent$}  {:<w_name$}  {:<w_id$}  {:<w_vol$}  {:<w_exp$}",
            project,
            r.kind.label(),
            r.name,
            r.sandbox.id(),
            r.volume_name,
            expires_str,
        );
    }

    // Spawn background setup per sandbox.
    let source = resolved.source;
    let workdir = resolved.workdir.clone();
    let repo_state = repo_state.map(Arc::new);

    let handles: Vec<_> = results
        .iter()
        .map(|r| {
            let setup_client = client.clone();
            let setup_sandbox = r.sandbox.clone();
            let workdir = workdir.clone();
            let cwd = cwd.clone();
            let repo_state = repo_state.clone();
            tokio::spawn(async move {
                let result = match source {
                    SourceStrategy::GitClone => {
                        if let Some(ref repo) = repo_state {
                            // The sandbox already has $GITHUB_TOKEN from its
                            // creation-time secrets, so we just tell the setup
                            // script whether to emit credential helper config.
                            setup_sandbox_repo(
                                setup_client,
                                setup_sandbox,
                                repo,
                                &workdir,
                                true, // github token is always injected at sandbox level
                            )
                            .await
                        } else {
                            // Not a git repo -- fall back to CWD upload.
                            eprintln!(
                                "Warning: not a git repo, falling back to CWD upload for {}",
                                setup_sandbox.id()
                            );
                            upload_cwd_to_sandbox(setup_client, setup_sandbox, cwd, workdir).await
                        }
                    }
                    SourceStrategy::UploadCwd => {
                        upload_cwd_to_sandbox(setup_client, setup_sandbox, cwd, workdir).await
                    }
                    SourceStrategy::None => Ok(()),
                };
                if let Err(ref e) = result {
                    eprintln!("Warning: background setup failed for sandbox: {e}");
                }
                result
            })
        })
        .collect();

    // Await all background tasks.
    let mut any_failed = false;
    for handle in handles {
        if let Err(e) = handle.await? {
            eprintln!("Setup error: {e}");
            any_failed = true;
        }
    }

    if any_failed {
        eprintln!("Some sandboxes failed setup (IDs were printed above).");
    } else {
        eprintln!("All sandboxes ready.");
    }

    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Create(args) => run_create(args).await,
        Command::Exec(args) => {
            let exit_code = run_exec(args).await?;
            std::process::exit(exit_code);
        }
        Command::Stream(args) => {
            let exit_code = run_stream(args).await?;
            std::process::exit(exit_code);
        }
    }
}
