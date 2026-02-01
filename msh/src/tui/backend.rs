use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use modal_rs::{
    ModalClient, SandboxListOptions, VolumeDeleteOptions, VolumeDownloadOptions, VolumeFileType,
    VolumeFromNameOptions, VolumeListFilesOptions, VolumeListOptions,
};
use path_slash::{PathBufExt, PathExt};
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc::UnboundedSender;
use tokio_stream::StreamExt;

use crate::commands::env_name;

use super::app::{BackendEvent, SandboxRow, VolumeEntryKind, VolumeEntryRow, VolumeRow};

#[derive(Clone)]
pub struct Backend {
    env: Option<String>,
    tx: UnboundedSender<BackendEvent>,
}

impl Backend {
    pub fn new(env: Option<String>, tx: UnboundedSender<BackendEvent>) -> Self {
        Self { env, tx }
    }

    pub fn refresh_sandboxes(&self) {
        let env = self.env.clone();
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let result = list_sandboxes(env).await.map_err(|err| err.to_string());
            let _ = tx.send(BackendEvent::SandboxesLoaded(result));
        });
    }

    pub fn refresh_volumes(&self) {
        let env = self.env.clone();
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let result = list_volumes(env).await.map_err(|err| err.to_string());
            let _ = tx.send(BackendEvent::VolumesLoaded(result));
        });
    }

    pub fn delete_volume(&self, name: String) {
        let env = self.env.clone();
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let result = delete_volume(env, &name)
                .await
                .map(|_| name)
                .map_err(|e| e.to_string());
            let _ = tx.send(BackendEvent::VolumeDeleted(result));
        });
    }

    pub fn download_volume(
        &self,
        name: String,
        remote_path: String,
        local_destination: Option<String>,
    ) {
        let env = self.env.clone();
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let result = download_volume_file(env, &name, &remote_path, local_destination)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(BackendEvent::VolumeDownloaded(result));
        });
    }

    pub fn list_volume_files(&self, volume_id: String, path: String) {
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let result = list_volume_files(&volume_id, &path)
                .await
                .map_err(|err| err.to_string());
            let _ = tx.send(BackendEvent::VolumeFilesListed {
                volume_id,
                path,
                result,
            });
        });
    }

    pub fn fetch_volume_file(&self, volume_id: String, path: String) {
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let result = fetch_volume_file(&volume_id, &path)
                .await
                .map_err(|err| err.to_string());
            let _ = tx.send(BackendEvent::VolumeFileLoaded {
                volume_id,
                path,
                result,
            });
        });
    }
}

async fn list_sandboxes(env: Option<String>) -> Result<Vec<SandboxRow>> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let sandboxes = client
        .sandboxes()
        .list(SandboxListOptions {
            environment_name: Some(environment),
            include_finished: false,
            ..SandboxListOptions::default()
        })
        .await?;

    let items = sandboxes
        .into_iter()
        .map(|s| SandboxRow {
            id: s.id.clone(),
            name: s.name.unwrap_or(s.id),
        })
        .collect();

    Ok(items)
}

async fn list_volumes(env: Option<String>) -> Result<Vec<VolumeRow>> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let volumes = client
        .volumes()
        .list(&environment, VolumeListOptions::default())
        .await?;

    let items = volumes
        .into_iter()
        .map(|v| {
            let canonical_name = v.name().map(|name| name.to_string());
            let display_name = canonical_name.clone().unwrap_or_else(|| v.id().to_string());
            VolumeRow {
                id: v.id().to_string(),
                name: display_name,
                canonical_name,
            }
        })
        .collect();

    Ok(items)
}

async fn delete_volume(env: Option<String>, name: &str) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;
    client
        .volumes()
        .delete(name, &environment, VolumeDeleteOptions::default())
        .await?;
    Ok(())
}

async fn download_volume_file(
    env: Option<String>,
    volume_name: &str,
    remote_path: &str,
    local_destination: Option<String>,
) -> Result<String> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let volume = client
        .volumes()
        .from_name(volume_name, &environment, VolumeFromNameOptions::default())
        .await?;

    let mut stream = client
        .volumes()
        .get_file_stream(&volume, remote_path, VolumeDownloadOptions::default())
        .await?;

    let dest = local_destination.unwrap_or_else(|| {
        Path::new(remote_path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("download")
            .to_string()
    });

    if dest == "-" {
        bail!("Downloading to stdout is not supported in TUI.");
    }

    if Path::new(&dest).exists() {
        bail!("File '{}' already exists.", dest);
    }

    let mut file = tokio::fs::File::create(&dest)
        .await
        .with_context(|| format!("Failed to create file: {}", dest))?;

    while let Some(chunk) = stream.next().await {
        let data = chunk?;
        file.write_all(&data).await?;
    }

    Ok(dest)
}

async fn list_volume_files(volume_id: &str, path: &str) -> Result<Vec<VolumeEntryRow>> {
    let mut client = ModalClient::connect().await?;
    let entries = client
        .volumes()
        .list_files(volume_id, path, VolumeListFilesOptions::default())
        .await?;

    let base_path = PathBuf::from_slash(path);
    let items = entries
        .into_iter()
        .map(|entry| {
            let full_path = resolve_entry_path(&base_path, &entry.path);
            let path_slash = full_path.to_slash_lossy().into_owned();
            let name = display_name(&full_path);
            let entry_type = match entry.file_type {
                VolumeFileType::Directory => VolumeEntryKind::Directory,
                VolumeFileType::File => VolumeEntryKind::File,
                _ => VolumeEntryKind::Other,
            };

            VolumeEntryRow {
                path: full_path,
                path_slash,
                name,
                entry_type,
                size: entry.size,
                mtime: entry.mtime,
            }
        })
        .collect();

    Ok(items)
}

async fn fetch_volume_file(volume_id: &str, path: &str) -> Result<Vec<u8>> {
    let mut client = ModalClient::connect().await?;
    client
        .volumes()
        .get_file_by_id(volume_id, path, VolumeDownloadOptions::default())
        .await
        .map_err(anyhow::Error::from)
}

fn resolve_entry_path(base: &Path, entry_path: &str) -> PathBuf {
    if entry_path.starts_with('/') {
        return PathBuf::from_slash(entry_path);
    }

    let base_slash = base.to_slash_lossy();
    let base_trimmed = base_slash.trim_start_matches('/');
    if !base_trimmed.is_empty()
        && (entry_path == base_trimmed || entry_path.starts_with(&format!("{}/", base_trimmed)))
    {
        return PathBuf::from_slash(&format!("/{}", entry_path));
    }

    base.join(PathBuf::from_slash(entry_path))
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "/".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use path_slash::PathBufExt;

    #[test]
    fn resolve_entry_path_handles_root_relative_paths() {
        let base = PathBuf::from_slash("/src");
        let path = resolve_entry_path(&base, "src/asi");
        assert_eq!(path.to_slash_lossy(), "/src/asi");
    }
}
