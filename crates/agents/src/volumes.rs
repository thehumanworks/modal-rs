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

fn resolve_workdir_volume_name(volume_name: Option<&str>) -> anyhow::Result<String> {
    if let Some(volume_name) = volume_name {
        let trimmed = volume_name.trim();
        if trimmed.is_empty() {
            return Err(anyhow::anyhow!("--name cannot be empty"));
        }
        return Ok(trimmed.to_string());
    }

    Ok(format!("agent-{}", uuid::Uuid::new_v4()))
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

pub async fn get_workdir_volume(
    client: &mut ModalClient,
    app: &App,
    volume_name: Option<&str>,
) -> anyhow::Result<Volume> {
    let resolved_name = resolve_workdir_volume_name(volume_name)?;
    let workdir_volume = client
        .volumes()
        .from_name(
            &resolved_name,
            &app.environment,
            VolumeFromNameOptions {
                create_if_missing: true,
                version: Some(VolumeFsVersion::V2),
            },
        )
        .await?;

    Ok(workdir_volume)
}

#[cfg(test)]
mod tests {
    use super::resolve_workdir_volume_name;

    #[test]
    fn resolve_workdir_volume_name_uses_explicit_name() {
        let name = resolve_workdir_volume_name(Some("my-workdir")).unwrap();
        assert_eq!(name, "my-workdir");
    }

    #[test]
    fn resolve_workdir_volume_name_rejects_blank_name() {
        let err = resolve_workdir_volume_name(Some("   ")).unwrap_err();
        assert!(err.to_string().contains("--name cannot be empty"));
    }

    #[test]
    fn resolve_workdir_volume_name_generates_default_name() {
        let name = resolve_workdir_volume_name(None).unwrap();
        assert!(name.starts_with("agent-"));
        assert!(name.len() > "agent-".len());
    }
}
