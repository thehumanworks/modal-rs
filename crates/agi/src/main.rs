use agi::{image::ImageService, sandbox::SandboxService};
use modal_rs::{AppOptions, ModalClient};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = modal_rs::enable_output();
    let mut client = ModalClient::connect().await?;
    let app = client
        .apps()
        .from_name("agi", "main", AppOptions::create_if_missing())
        .await?;

    let mut is = ImageService::new(&mut client);
    let codex_image = is.get_image_from_config("codex").await?;
    println!("Codex Image ID: {}", codex_image.id()?);

    let mut sb_service = SandboxService::new(&mut client);
    let sb = sb_service
        .create_or_get_sandbox(None, &app, &codex_image, None)
        .await?;
    println!("Sandbox ID: {}", sb.id());
    sb_service.terminate_sandboxes(None, &app, true).await?;

    Ok(())
}
