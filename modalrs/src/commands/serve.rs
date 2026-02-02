use anyhow::Result;
use clap::Args;

use super::not_implemented;

#[derive(Args)]
pub struct ServeArgs {
    #[arg(help = "Path to Python file or module")]
    pub app_ref: String,

    #[arg(long, help = "Server timeout")]
    pub timeout: Option<f64>,

    #[arg(short = 'm', help = "Interpret APP_REF as module path")]
    pub module: bool,

    #[arg(long, help = "Show timestamps in logs")]
    pub timestamps: bool,
}

pub async fn run(_args: ServeArgs, _env: Option<String>) -> Result<()> {
    not_implemented("serve")
}
