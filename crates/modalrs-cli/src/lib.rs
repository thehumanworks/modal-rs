pub mod cli;
pub mod context;
pub mod ops;
pub mod tui;

pub async fn run() -> anyhow::Result<()> {
    cli::run().await
}
