use anyhow::Result;
use clap::{Args, Subcommand};

use super::not_implemented;

#[derive(Args)]
pub struct ContainerArgs {
    #[command(subcommand)]
    pub command: ContainerCommands,
}

#[derive(Subcommand)]
pub enum ContainerCommands {
    /// List running containers
    List {
        #[arg(short, long, help = "Environment")]
        env: Option<String>,
        #[arg(long, help = "Output as JSON")]
        json: bool,
    },
    /// Stream logs from a container
    Logs {
        #[arg(help = "Container ID")]
        container_id: String,
        #[arg(long, help = "Show timestamps")]
        timestamps: bool,
    },
    /// Execute a command in a container
    Exec {
        #[arg(help = "Container ID")]
        container_id: String,
        #[arg(trailing_var_arg = true, help = "Command to execute")]
        command: Vec<String>,
        #[arg(long, help = "Allocate a PTY")]
        pty: bool,
    },
    /// Stop a running container
    Stop {
        #[arg(help = "Container ID")]
        container_id: String,
    },
}

pub async fn run(args: ContainerArgs) -> Result<()> {
    match args.command {
        ContainerCommands::List { .. } => not_implemented("container list"),
        ContainerCommands::Logs { .. } => not_implemented("container logs"),
        ContainerCommands::Exec { .. } => not_implemented("container exec"),
        ContainerCommands::Stop { .. } => not_implemented("container stop"),
    }
}
