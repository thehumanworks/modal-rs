use crate::git_sync;
use crate::state::{ProjectState, SandboxInfo};
use anyhow::{Context, Result};
use chrono::Utc;
use colored::*;
use modal_rs::{
    agent_images, App, AppOptions, ModalClient, Sandbox, SandboxExecOptions, SandboxOptions,
    SandboxPtyInfo, SecretFromNameOptions,
};
use std::collections::HashMap;
use std::io::{stdin, stdout, BufRead, Read, Write};
use std::path::PathBuf;

pub struct SandboxManager {
    client: ModalClient,
    app: App,
    project_path: PathBuf,
    git_repo: Option<String>,
    branch: Option<String>,
}

impl SandboxManager {
    pub async fn new(
        path: PathBuf,
        git_repo: Option<String>,
        branch: Option<String>,
    ) -> Result<Self> {
        println!("{}", "Initializing Modal Client...".blue());
        let mut client = ModalClient::connect().await?;
        let app = client
            .apps()
            .from_name("asi", "main", AppOptions::default())
            .await?;
        Ok(Self {
            client,
            app,
            project_path: path,
            git_repo: git_repo.clone(),
            branch: branch.clone(),
        })
    }

    pub async fn handle_session(
        &mut self,
        type_key: &str,
        id_opt: Option<String>,
        exec_opt: Option<Vec<String>>,
        mosh: bool,
    ) -> Result<()> {
        let mut state = ProjectState::load(&self.project_path)?;

        // 1. Resolve Sandbox
        let (sandbox, _is_new) = if let Some(id) = id_opt {
            println!("{} existing sandbox: {}", "Attaching to".green(), id);
            // Assuming SDK has a method to get existing sandbox handle
            (Sandbox::from_id(&mut self.client, &id).await?, false)
        } else {
            println!("{} new {} sandbox...", "Creating".green(), type_key);
            let image = match type_key {
                "codex" => {
                    self.client
                        .images()
                        .from_id("im-MNq8p50YnU7ARrCzF5beOE")
                        .await?
                }
                "claude" => {
                    self.client
                        .images()
                        .from_id("im-QHjQL3KRln3TDXnyeiuQ0c")
                        .await?
                }
                _ => return Err(anyhow::anyhow!("Invalid sandbox type: {}", type_key)),
            };

            // Secrets
            let claude_secret = self
                .client
                .secrets()
                .from_name(
                    "claude-code",
                    &self.app.environment,
                    SecretFromNameOptions::default()
                        .with_required_keys(vec!["CLAUDE_CODE_OAUTH_TOKEN".to_string()]),
                )
                .await?;

            let github_secret = self
                .client
                .secrets()
                .from_name(
                    "github",
                    &self.app.environment,
                    SecretFromNameOptions::default()
                        .with_required_keys(vec!["GITHUB_TOKEN".to_string()]),
                )
                .await?;

            // Create Sandbox
            let sb = self
                .client
                .sandboxes()
                .create(
                    &self.app,
                    &image,
                    SandboxOptions::default()
                        .with_env(HashMap::from_iter([(
                            "IS_SANDBOX".to_string(),
                            "1".to_string(),
                        )]))
                        .with_secrets(vec![claude_secret, github_secret])
                        .with_workdir("/workdir"),
                )
                .await?;
            let id = sb.id().to_string();

            state.add_sandbox(SandboxInfo {
                id: id.clone(),
                image_type: type_key.to_string(),
                created_at: Utc::now(),
                status: "Active".to_string(),
            });
            state.save(&self.project_path)?;

            (sb, true)
        };

        // 2. Git Sync
        if let Some(git_repo) = &self.git_repo {
            git_sync::git_clone(
                &mut self.client,
                &sandbox,
                git_repo,
                self.branch.as_deref(),
                None,
            )
            .await?;
        }

        // 3. Execution
        if let Some(args) = exec_opt {
            let cmd = args.join(" ");
            println!("{} {}", "Executing:".bold(), cmd);
            let output = sandbox
                .exec(
                    &mut self.client,
                    SandboxExecOptions::new(vec!["/bin/bash", "-c", &cmd]),
                )
                .await?;
            println!("{}", String::from_utf8_lossy(&output.stdout.unwrap()));
            eprintln!("{}", String::from_utf8_lossy(&output.stderr.unwrap()));
        } else {
            if mosh {
                println!("{}", "Launching Mosh session...".purple());
                // Integration point: sandbox.mosh() or system call
            } else {
                let mut out = stdout();
                let mut input = stdin().lock();

                println!("{}", "Launching interactive shell...\n".bright_cyan());
                out.write_all("modalbox>> ".as_bytes())?;
                out.flush()?;
                while let Some(Ok(line)) = input.by_ref().lines().next() {
                    let p = sandbox
                        .exec(
                            &mut self.client,
                            SandboxExecOptions::new(vec!["/bin/bash", "-c", &line]).with_pty_info(
                                SandboxPtyInfo::shell(24, 80)
                                    .with_pty_type(modal_rs::SandboxPtyType::Shell),
                            ),
                        )
                        .await?;
                    if p.exit_status.is_success() {
                        println!(
                            "!>> {}",
                            String::from_utf8_lossy(&p.stdout.unwrap()).bright_cyan()
                        );
                    } else {
                        eprintln!(
                            "!>> {}",
                            String::from_utf8_lossy(&p.stderr.unwrap()).bright_red()
                        );
                    }
                    out.write_all("modalbox>> ".as_bytes())?;
                    out.flush()?;
                }
            }
        }

        Ok(())
    }
}
