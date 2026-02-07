use anyhow::Result;
use clap::Args;

use super::not_implemented;

#[derive(Args)]
pub struct DeployArgs {
    #[arg(help = "Path to Python file or module")]
    pub app_ref: String,

    #[arg(long, help = "Deployment name override")]
    pub name: Option<String>,

    #[arg(long, help = "Stream logs after deployment")]
    pub stream_logs: bool,

    #[arg(long, help = "Version tag")]
    pub tag: Option<String>,

    #[arg(short = 'm', help = "Interpret APP_REF as module path")]
    pub module: bool,

    #[arg(long, help = "Show timestamps in logs")]
    pub timestamps: bool,
}

pub async fn run(_args: DeployArgs, _env: Option<String>) -> Result<()> {
    not_implemented("deploy")
}
