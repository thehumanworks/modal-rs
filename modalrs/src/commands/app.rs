use anyhow::Result;
use clap::{Args, Subcommand};

use super::not_implemented;

#[derive(Args)]
pub struct AppArgs {
    #[command(subcommand)]
    pub command: AppCommands,
}

#[derive(Subcommand)]
pub enum AppCommands {
    /// List deployed apps
    List {
        #[arg(short, long, help = "Environment")]
        env: Option<String>,
        #[arg(long, help = "Output as JSON")]
        json: bool,
    },
    /// Stream logs from an app
    Logs {
        #[arg(help = "App name or ID")]
        app: String,
        #[arg(short, long, help = "Environment")]
        env: Option<String>,
        #[arg(long, help = "Show timestamps")]
        timestamps: bool,
    },
    /// Rollback to a previous deployment version
    Rollback {
        #[arg(help = "App name or ID")]
        app: String,
        #[arg(help = "Version to rollback to (e.g., v3)")]
        version: Option<String>,
        #[arg(short, long, help = "Environment")]
        env: Option<String>,
    },
    /// Stop a deployed app
    Stop {
        #[arg(help = "App name or ID")]
        app: String,
        #[arg(short, long, help = "Environment")]
        env: Option<String>,
    },
    /// Show deployment history
    History {
        #[arg(help = "App name or ID")]
        app: String,
        #[arg(short, long, help = "Environment")]
        env: Option<String>,
        #[arg(long, help = "Output as JSON")]
        json: bool,
    },
}

pub async fn run(args: AppArgs) -> Result<()> {
    match args.command {
        AppCommands::List { .. } => not_implemented("app list"),
        AppCommands::Logs { .. } => not_implemented("app logs"),
        AppCommands::Rollback { .. } => not_implemented("app rollback"),
        AppCommands::Stop { .. } => not_implemented("app stop"),
        AppCommands::History { .. } => not_implemented("app history"),
    }
}
