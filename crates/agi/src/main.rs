#[tokio::main]
async fn main() -> anyhow::Result<()> {
    agi::cli::run().await
}
