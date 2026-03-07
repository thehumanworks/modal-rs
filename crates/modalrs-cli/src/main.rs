#[tokio::main]
async fn main() -> anyhow::Result<()> {
    modalrs_cli::run().await
}
