use anyhow::Result;
use clap::Args;

#[derive(Args)]
pub struct WebArgs {
    /// Port to listen on
    #[arg(short, long, default_value = "8080")]
    pub port: u16,

    /// Bind address
    #[arg(long, default_value = "127.0.0.1")]
    pub bind: String,

    /// Path to frontend build (dev mode serves from this)
    #[arg(long)]
    pub frontend_dir: Option<String>,

    /// Open browser on startup
    #[arg(long)]
    pub open: bool,
}

pub async fn run(args: WebArgs) -> Result<()> {
    crate::web::server::start(args).await
}
