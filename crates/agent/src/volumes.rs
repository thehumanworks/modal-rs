use modal_rs::{
    App, ModalClient, Volume, VolumeFromNameOptions, VolumeFsVersion, VolumeUploadFile,
    VolumeUploadOptions,
};

fn create_codex_auth_file() -> anyhow::Result<VolumeUploadFile> {
    let auth_file = std::fs::read(dirs::home_dir().unwrap().join(".codex").join("auth.json"))?;
    Ok(VolumeUploadFile::new("/auth.json", auth_file))
}

fn create_codex_config_file() -> anyhow::Result<VolumeUploadFile> {
    let config_file = std::fs::read(dirs::home_dir().unwrap().join(".codex").join("config.toml"))?;
    Ok(VolumeUploadFile::new("/config.toml", config_file))
}

async fn batch_upload(
    client: &mut ModalClient,
    volume: &Volume,
    files: Vec<VolumeUploadFile>,
) -> anyhow::Result<()> {
    client
        .volumes()
        .upload(
            volume,
            files,
            VolumeUploadOptions {
                overwrite: true,
                put_concurrency: 32,
            },
        )
        .await?;
    Ok(())
}

pub async fn get_codex_config_volume(
    client: &mut ModalClient,
    app: &App,
    force_refresh: bool,
) -> anyhow::Result<Volume> {
    let codex_volume = client
        .volumes()
        .from_name(
            "dot-codex",
            &app.environment,
            VolumeFromNameOptions {
                create_if_missing: true,
                version: Some(VolumeFsVersion::V2),
            },
        )
        .await?;

    if force_refresh {
        batch_upload(
            client,
            &codex_volume,
            vec![create_codex_auth_file()?, create_codex_config_file()?],
        )
        .await?;
    }

    Ok(codex_volume)
}

pub async fn get_workdir_volume(client: &mut ModalClient, app: &App) -> anyhow::Result<Volume> {
    let workdir_volume = client
        .volumes()
        .from_name(
            &format!("agent-{}", uuid::Uuid::new_v4()),
            &app.environment,
            VolumeFromNameOptions {
                create_if_missing: true,
                version: Some(VolumeFsVersion::V2),
            },
        )
        .await?;

    Ok(workdir_volume)
}
