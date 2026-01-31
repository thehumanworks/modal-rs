use anyhow::Result;
use clap::Args;

use super::not_implemented;

#[derive(Args)]
pub struct RunArgs {
    #[arg(help = "Function reference (file::func or module::app.func)")]
    pub func_ref: String,

    #[arg(short = 'w', long, help = "Write result to file")]
    pub write_result: Option<String>,

    #[arg(short, long, help = "Suppress progress indicators")]
    pub quiet: bool,

    #[arg(short, long, help = "Keep running after disconnect")]
    pub detach: bool,

    #[arg(short, long, help = "Interactive mode")]
    pub interactive: bool,

    #[arg(short = 'm', help = "Interpret as module path")]
    pub module: bool,

    #[arg(long, help = "Show timestamps in logs")]
    pub timestamps: bool,

    #[arg(trailing_var_arg = true, help = "Arguments to pass to function")]
    pub args: Vec<String>,
}

pub async fn run(_args: RunArgs, _env: Option<String>) -> Result<()> {
    not_implemented("run")
}
