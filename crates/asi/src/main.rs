use std::sync::Arc;

use clap::Parser;
use modal_rs::agent_images::{self, ensure_image_builder_app};
use modal_rs::{AppOptions, ModalClient, enable_output};

use asi::cli::{Cli, Command, CreateArgs, ImageArgs, SourceStrategy};
use asi::config::{ResolvedConfig, load_config};
use asi::exec::run_exec;
use asi::git::detect_repo_state;
use asi::sandbox::{SandboxKind, create_many_sandboxes};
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
    let sandboxes =
        create_many_sandboxes(&mut client, &app, image.as_ref(), &batches, &resolved).await?;

    // Print IDs immediately -- user is unblocked.
    for sb in &sandboxes {
        println!("{}", sb.id());
    }

    // Spawn background setup per sandbox.
    let source = resolved.source;
    let workdir = resolved.workdir.clone();
    let repo_state = repo_state.map(Arc::new);

    let handles: Vec<_> = sandboxes
        .iter()
        .map(|sb| {
            let setup_client = client.clone();
            let setup_sandbox = sb.clone();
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

async fn run_image(args: ImageArgs) -> anyhow::Result<()> {
    let _guard = enable_output();

    if !args.codex && !args.claude {
        eprintln!("Nothing to do: specify --codex and/or --claude.");
        return Ok(());
    }

    let mut client = ModalClient::connect().await?;
    let app = ensure_image_builder_app(&mut client, &args.environment, "image-builder").await?;
    let use_latest = !args.rebuild;

    if args.codex {
        eprintln!("Resolving Codex image (rebuild={})…", args.rebuild);
        let image = if use_latest {
            agent_images::get_codex_image(&mut client, &args.environment, &app, true).await?
        } else {
            agent_images::build_codex_image(&mut client, &args.environment, &app).await?
        };
        println!("codex: {}", image.id()?);
    }

    if args.claude {
        eprintln!("Resolving Claude Code image (rebuild={})…", args.rebuild);
        let image = if use_latest {
            agent_images::get_claude_code_image(&mut client, &args.environment, &app, true).await?
        } else {
            agent_images::build_claude_code_image(&mut client, &args.environment, &app).await?
        };
        println!("claude: {}", image.id()?);
    }

    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Create(args) => run_create(args).await,
        Command::Exec(args) => {
            let exit_code = if args.remote {
                asi::exec::run_remote(args).await?
            } else {
                run_exec(args).await?
            };
            std::process::exit(exit_code);
        }
        Command::Spawn(args) => asi::exec::run_spawn(args).await,
        Command::Poll(args) => asi::exec::run_poll(args).await,
        Command::Image(args) => run_image(args).await,
    }
}
