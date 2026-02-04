use modal_rs as modal;
use modal_rs::{AppLogsOptions, AppOptions, Image, OutputLogEntry};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Enable global SDK output for operations that emit logs (e.g. image builds).
    let _guard = modal::enable_output();

    let mut client = modal::ModalClient::connect().await?;
    let app = client
        .app()
        .from_name("example-app", "main", AppOptions::create_if_missing())
        .await?;

    // Image build logs will be emitted because output is enabled.
    let mut image = Image::from_registry("python:3.12-slim").run_commands(["python -V"])?;
    image.build(&mut client, &app).await?;

    // You can also stream logs directly, independent of the global output gate.
    let mut app_service = client.app();
    let mut follower = app_service.logs_follow(&app, AppLogsOptions::default(), true);
    while let Some(batch) = follower.next_batch().await? {
        for entry in batch.entries {
            let output_entry = OutputLogEntry {
                message: entry.message,
                timestamp: entry.timestamp,
                timestamp_ns: entry.timestamp_ns,
                file_descriptor: Some(entry.file_descriptor),
            };
            modal::output::write_output(&output_entry)?;
        }
    }

    Ok(())
}
