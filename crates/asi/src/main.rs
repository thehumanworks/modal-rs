mod git_sync;
mod sandbox_manager;
mod state;
mod tui;

use crate::sandbox_manager::SandboxManager;
use anyhow::Result;
use clap::{Parser, Subcommand};
use std::env;

#[derive(Parser)]
#[command(name = "asi")]
#[command(about = "Modal Agent Sandbox Interface", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Start or attach to a Codex sandbox
    Codex {
        /// Execute a command remotely
        #[arg(last = true)]
        exec: Option<Vec<String>>,

        /// Attach to a specific existing sandbox ID
        #[arg(long)]
        id: Option<String>,

        /// Use Mosh for the session
        #[arg(long)]
        mosh: bool,

        #[arg(long, short)]
        git_repo: Option<String>,

        #[arg(long, short)]
        branch: Option<String>,
    },
    /// Start or attach to a Claude sandbox
    Claude {
        #[arg(last = true)]
        exec: Option<Vec<String>>,
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        mosh: bool,
        #[arg(long, short)]
        git_repo: Option<String>,

        #[arg(long, short)]
        branch: Option<String>,
    },
    /// Open the TUI dashboard
    Tui,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let current_dir = env::current_dir()?;

    match cli.command {
        Commands::Codex {
            exec,
            id,
            mosh,
            git_repo,
            branch,
        } => {
            let mut manager = SandboxManager::new(current_dir, git_repo, branch).await?;
            manager.handle_session("codex", id, exec, mosh).await?;
        }
        Commands::Claude {
            exec,
            id,
            mosh,
            git_repo,
            branch,
        } => {
            let mut manager = SandboxManager::new(current_dir, git_repo, branch).await?;
            manager.handle_session("claude", id, exec, mosh).await?;
        }
        Commands::Tui => {
            tui::run_tui(&current_dir)?;
        }
    }

    Ok(())
}
