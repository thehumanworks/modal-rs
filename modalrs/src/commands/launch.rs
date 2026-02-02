use anyhow::Result;
use clap::{Args, Subcommand};

use super::not_implemented;

#[derive(Args)]
pub struct LaunchArgs {
    #[command(subcommand)]
    pub command: LaunchCommands,
}

#[derive(Subcommand)]
pub enum LaunchCommands {
    /// Launch a Jupyter notebook
    Jupyter {
        #[arg(long, default_value = "8", help = "CPU count")]
        cpu: u32,
        #[arg(long, default_value = "32768", help = "Memory in MiB")]
        memory: u32,
        #[arg(long, help = "GPU request (e.g., a10g, a100:4)")]
        gpu: Option<String>,
        #[arg(long, default_value = "3600", help = "Timeout in seconds")]
        timeout: u32,
        #[arg(long, default_value = "ubuntu:22.04", help = "Container image")]
        image: String,
        #[arg(long, default_value = "3.11", help = "Python version to add")]
        add_python: String,
        #[arg(long, help = "Mount path")]
        mount: Option<String>,
        #[arg(long, help = "Volume to mount")]
        volume: Option<String>,
        #[arg(long, help = "Keep running after CLI exits")]
        detach: bool,
    },
    /// Launch VS Code server
    Vscode {
        #[arg(long, default_value = "8", help = "CPU count")]
        cpu: u32,
        #[arg(long, default_value = "32768", help = "Memory in MiB")]
        memory: u32,
        #[arg(long, help = "GPU request")]
        gpu: Option<String>,
        #[arg(long, default_value = "3600", help = "Timeout in seconds")]
        timeout: u32,
        #[arg(long, default_value = "debian:12", help = "Container image")]
        image: String,
        #[arg(long, help = "Mount path")]
        mount: Option<String>,
        #[arg(long, help = "Volume to mount")]
        volume: Option<String>,
        #[arg(long, help = "Keep running after CLI exits")]
        detach: bool,
    },
}

pub async fn run(args: LaunchArgs, _env: Option<String>) -> Result<()> {
    match args.command {
        LaunchCommands::Jupyter { .. } => not_implemented("launch jupyter"),
        LaunchCommands::Vscode { .. } => not_implemented("launch vscode"),
    }
}
