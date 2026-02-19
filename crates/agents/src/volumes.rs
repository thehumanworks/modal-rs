use modal_rs::{
    App, ModalClient, Volume, VolumeDeleteOptions, VolumeFromNameOptions, VolumeFsVersion,
    VolumeListFilesOptions, VolumeListOptions, VolumeUploadFile, VolumeUploadOptions,
};

const WORKDIR_OWNER_MARKER_PREFIX: &str = "/.__agents_workdir_owner";

fn normalize_marker_component(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

fn workdir_owner_marker_path(
    app_name: &str,
    environment: &str,
    managed_for_cleanup: bool,
) -> String {
    let app_name = normalize_marker_component(app_name);
    let environment = normalize_marker_component(environment);
    let mode = if managed_for_cleanup {
        "managed"
    } else {
        "custom"
    };
    format!("{WORKDIR_OWNER_MARKER_PREFIX}__{app_name}__{environment}__{mode}")
}

fn create_codex_auth_file() -> anyhow::Result<VolumeUploadFile> {
    let home_dir =
        dirs::home_dir().ok_or_else(|| anyhow::anyhow!("Could not resolve home directory"))?;
    let path = home_dir.join(".codex").join("auth.json");
    let auth_file = std::fs::read(&path)
        .map_err(|err| anyhow::anyhow!("Failed to read {}: {}", path.display(), err))?;
    Ok(VolumeUploadFile::new("/auth.json", auth_file))
}

fn create_codex_config_file() -> anyhow::Result<VolumeUploadFile> {
    let home_dir =
        dirs::home_dir().ok_or_else(|| anyhow::anyhow!("Could not resolve home directory"))?;
    let path = home_dir.join(".codex").join("config.toml");
    let config_file = std::fs::read(&path)
        .map_err(|err| anyhow::anyhow!("Failed to read {}: {}", path.display(), err))?;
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

pub async fn delete_workdir_volume(
    client: &mut ModalClient,
    environment: &str,
    volume_name: &str,
) -> anyhow::Result<()> {
    client
        .volumes()
        .delete(
            volume_name,
            environment,
            VolumeDeleteOptions::allow_missing(),
        )
        .await?;
    Ok(())
}

pub async fn mark_workdir_volume_owned(
    client: &mut ModalClient,
    volume: &Volume,
    app_name: &str,
    environment: &str,
    managed_for_cleanup: bool,
) -> anyhow::Result<()> {
    let owner_marker_path = workdir_owner_marker_path(app_name, environment, managed_for_cleanup);
    let owner_marker = format!(
        "app={app_name}\nenvironment={environment}\nmanaged_for_cleanup={managed_for_cleanup}\n"
    );
    batch_upload(
        client,
        volume,
        vec![VolumeUploadFile::new(
            owner_marker_path,
            owner_marker.into_bytes(),
        )],
    )
    .await
}

fn workdir_owner_marker_matches(path: &str, expected_marker_path: &str) -> bool {
    let normalized = path.trim_start_matches("./");
    normalized == expected_marker_path || normalized == expected_marker_path.trim_start_matches('/')
}

pub async fn workdir_volume_has_owner_marker(
    client: &mut ModalClient,
    app_name: &str,
    environment: &str,
    volume_name: &str,
    managed_for_cleanup: bool,
) -> anyhow::Result<bool> {
    let expected_marker_path =
        workdir_owner_marker_path(app_name, environment, managed_for_cleanup);
    let volumes = client
        .volumes()
        .list(environment, VolumeListOptions::default())
        .await?;
    let Some(volume) = volumes
        .into_iter()
        .find(|volume| volume.name() == Some(volume_name))
    else {
        return Ok(false);
    };

    let entries = match client
        .volumes()
        .list_files(volume.id(), "/", VolumeListFilesOptions::recursive())
        .await
    {
        Ok(entries) => entries,
        Err(_) => return Ok(false),
    };

    Ok(entries
        .iter()
        .any(|entry| workdir_owner_marker_matches(&entry.path, &expected_marker_path)))
}

#[cfg(test)]
mod tests {
    use super::{
        resolve_workdir_volume_name, workdir_owner_marker_matches, workdir_owner_marker_path,
    };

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

    #[test]
    fn workdir_owner_marker_matches_root_paths() {
        let expected = workdir_owner_marker_path("agent", "main", true);
        assert!(workdir_owner_marker_matches(&expected, &expected));
        assert!(workdir_owner_marker_matches(
            expected.trim_start_matches('/'),
            &expected
        ));
        assert!(workdir_owner_marker_matches(
            &format!("./{}", expected.trim_start_matches('/')),
            &expected
        ));
        assert!(!workdir_owner_marker_matches(
            &format!("/tmp/{}", expected.trim_start_matches('/')),
            &expected
        ));
    }

    #[test]
    fn workdir_owner_marker_path_includes_scope_and_mode() {
        assert_eq!(
            workdir_owner_marker_path("my-app", "main", true),
            "/.__agents_workdir_owner__my-app__main__managed"
        );
        assert_eq!(
            workdir_owner_marker_path("my app", "dev/env", false),
            "/.__agents_workdir_owner__my_app__dev_env__custom"
        );
    }
}
