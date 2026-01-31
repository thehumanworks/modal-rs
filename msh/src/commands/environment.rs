use anyhow::Result;
use clap::{Args, Subcommand};

use super::not_implemented;

#[derive(Args)]
pub struct EnvironmentArgs {
    #[command(subcommand)]
    pub command: EnvironmentCommands,
}

#[derive(Subcommand)]
pub enum EnvironmentCommands {
    /// List environments
    List {
        #[arg(long, help = "Output as JSON")]
        json: bool,
    },
    /// Create an environment
    Create {
        #[arg(help = "Environment name")]
        name: String,
    },
    /// Delete an environment
    Delete {
        #[arg(help = "Environment name")]
        name: String,
        #[arg(short, long, help = "Skip confirmation")]
        yes: bool,
    },
    /// Update an environment
    Update {
        #[arg(help = "Current environment name")]
        name: String,
        #[arg(long, help = "New name")]
        set_name: Option<String>,
        #[arg(long, help = "Web suffix")]
        set_web_suffix: Option<String>,
    },
}

pub async fn run(args: EnvironmentArgs) -> Result<()> {
    match args.command {
        EnvironmentCommands::List { .. } => not_implemented("environment list"),
        EnvironmentCommands::Create { .. } => not_implemented("environment create"),
        EnvironmentCommands::Delete { .. } => not_implemented("environment delete"),
        EnvironmentCommands::Update { .. } => not_implemented("environment update"),
    }
}
