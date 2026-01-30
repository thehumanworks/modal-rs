use modal_rs::{AppOptions, ModalClient, SandboxOptions, SandboxVolumeMount, VolumeFromNameOptions, VolumeUploadFile, VolumeUploadOptions};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut client = ModalClient::connect().await?;
    let app = client.app().from_name("boxed","main", AppOptions::create_if_missing()).await?;
    let image = client.image().from_id("im-WvQtea3MvL6X7KP65Rtv3n").await?;

    let volume = client.volumes().from_name("modal-rs", "main", VolumeFromNameOptions::create_if_missing().with_version(modal_rs::VolumeFsVersion::V2)).await?;
    
    let vuf = VolumeUploadFile::new("Cargo.toml", std::fs::read("Cargo.toml")?);
    client.volumes().upload(&volume, vec![vuf], VolumeUploadOptions::overwrite()).await?;

    let n = 10;

    // Spawn N sandbox creates concurrently.
    // (Rayon + `async` won't run/await these futures; use Tokio tasks instead.)
    let mut join_set = tokio::task::JoinSet::new();
    for _ in 0..n {
        // Clone per-iteration so we don't move captured values into a `Fn` closure.
        let mut client_i = client.clone();
        let app_i = app.clone();
        let image_i = image.clone();
        let volume_i = volume.clone();

        join_set.spawn(async move {
            let sandbox = client_i
                .sandbox()
                .create(
                    &app_i,
                    &image_i,
                    SandboxOptions::default()
                        .with_workdir("/workdir")
                        .with_volumes(vec![SandboxVolumeMount::new(volume_i.id(), "/workdir")])
                        .with_timeout(86400)
                        .with_idle_timeout(3600),
                )
                .await?;
            println!("Sandbox ID: {}", sandbox.id());
            anyhow::Ok(())
        });
    }

    while let Some(res) = join_set.join_next().await {
        // JoinError (panic/cancel) and task error (anyhow)
        res??;
    }

    Ok(())
}