use anyhow::Result;
use clap::Args;

use super::not_implemented;

#[derive(Args)]
pub struct ShellArgs {
    #[arg(help = "Reference (container ID, sandbox ID, file path, or module)")]
    pub reference: Option<String>,

    #[arg(short, long, default_value = "/bin/bash", help = "Command to run")]
    pub cmd: String,

    #[arg(long, help = "Container image tag")]
    pub image: Option<String>,

    #[arg(long, help = "Python version to add")]
    pub add_python: Option<String>,

    #[arg(long, action = clap::ArgAction::Append, help = "Mount named volume")]
    pub volume: Vec<String>,

    #[arg(long, action = clap::ArgAction::Append, help = "Mount local path")]
    pub add_local: Vec<String>,

    #[arg(long, action = clap::ArgAction::Append, help = "Mount named secret")]
    pub secret: Vec<String>,

    #[arg(long, help = "CPU count")]
    pub cpu: Option<u32>,

    #[arg(long, help = "Memory in MiB")]
    pub memory: Option<u32>,

    #[arg(long, help = "GPU request")]
    pub gpu: Option<String>,

    #[arg(long, help = "Cloud provider (aws, gcp, oci, auto)")]
    pub cloud: Option<String>,

    #[arg(long, help = "Region or comma-separated list")]
    pub region: Option<String>,

    #[arg(long, help = "Run with PTY")]
    pub pty: bool,

    #[arg(short = 'm', help = "Interpret as module path")]
    pub module: bool,
}

pub async fn run(_args: ShellArgs, _env: Option<String>) -> Result<()> {
    not_implemented("shell")
}
