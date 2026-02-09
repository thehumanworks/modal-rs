use std::path::{Path, PathBuf};
use std::process::Stdio;
use anyhow::{Context, Result, bail};
use modal_rs::{
    ModalClient, SandboxListOptions, VolumeDeleteOptions, VolumeDownloadOptions, VolumeFileType, VolumeFromNameOptions, VolumeListFilesOptions, VolumeListOptions
};
use path_slash::{PathBufExt, PathExt};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;
use tokio_stream::StreamExt;

use crate::commands::env_name;

use super::app::{
    BackendEvent, CopyOutcome, SandboxRow, TunnelRow, VOLUME_PREVIEW_LIMIT, VolumeEntryKind,
    VolumeEntryRow, VolumeRow,
};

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

    pub fn terminate_sandbox(&self, id: String, name: String) {
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let result = terminate_sandbox(&id)
                .await
                .map(|_| name)
                .map_err(|err| err.to_string());
            let _ = tx.send(BackendEvent::SandboxTerminated(result));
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

    pub fn copy_volume_file(&self, volume_id: String, path: String) {
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let result = copy_volume_file(&volume_id, &path)
                .await
                .map_err(|err| err.to_string());
            let _ = tx.send(BackendEvent::VolumeFileCopied(result));
        });
    }

    pub fn download_volume_file_by_id(
        &self,
        volume_id: String,
        path: String,
        local_destination: Option<String>,
    ) {
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let result = download_volume_file_by_id(&volume_id, &path, local_destination).await;
            let result = result.map_err(|err| err.to_string());
            let _ = tx.send(BackendEvent::VolumeFileDownloaded(result));
        });
    }

    pub fn download_volume_directory_by_id(
        &self,
        volume_id: String,
        path: String,
        local_destination: Option<String>,
    ) {
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let result =
                download_volume_directory_by_id(&volume_id, &path, local_destination).await;
            let result = result.map_err(|err| err.to_string());
            let _ = tx.send(BackendEvent::VolumeDirectoryDownloaded(result));
        });
    }

    pub fn refresh_tunnels(&self, sandbox_id: String) {
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let result = fetch_tunnels(&sandbox_id)
                .await
                .map_err(|err| err.to_string());
            let _ = tx.send(BackendEvent::TunnelsLoaded(result));
        });
    }

    pub fn terminate_all_sandboxes(&self) {
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let result = terminate_all_sandboxes()
                .await
                .map_err(|err| err.to_string());
            let _ = tx.send(BackendEvent::AllSandboxesTerminated(result));
        });
    }

    pub fn delete_all_volumes(&self) {
        let env = self.env.clone();
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let result = delete_all_volumes(env)
                .await
                .map_err(|err| err.to_string());
            let _ = tx.send(BackendEvent::AllVolumesDeleted(result));
        });
    }

    pub fn copy_text(&self, text: String) {
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let result = copy_bytes_to_clipboard(text.as_bytes())
                .await
                .map_err(|err| err.to_string());
            let _ = tx.send(BackendEvent::TextCopied(result));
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

async fn terminate_sandbox(sandbox_id: &str) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let sandbox = client.sandboxes().from_id(sandbox_id).await?;
    client.sandboxes().terminate(&sandbox).await?;
    Ok(())
}

async fn terminate_all_sandboxes() -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let list_results = client.sandboxes().list(SandboxListOptions::default()).await?;
    for info in list_results {
        let sb = client.sandboxes().from_id(&info.id).await?;
        client.sandboxes().terminate(&sb).await?;
    }
    Ok(())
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

async fn delete_all_volumes(env: Option<String>) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;
    let volumes = client.volumes().list(&environment, VolumeListOptions::default()).await?;
    for volume in volumes {
        if let Some(name) = volume.name() {
            client.volumes().delete(name, &environment, VolumeDeleteOptions { allow_missing: true }).await?;
        }
    }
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

async fn copy_volume_file(volume_id: &str, path: &str) -> Result<CopyOutcome> {
    let mut client = ModalClient::connect().await?;
    let bytes = client
        .volumes()
        .get_file_by_id(volume_id, path, VolumeDownloadOptions::default())
        .await?;

    if bytes.len() > VOLUME_PREVIEW_LIMIT {
        return Ok(CopyOutcome::TooLarge);
    }

    if std::str::from_utf8(&bytes).is_err() {
        return Ok(CopyOutcome::Binary);
    }

    copy_bytes_to_clipboard(&bytes).await?;
    Ok(CopyOutcome::Copied)
}

async fn copy_bytes_to_clipboard(bytes: &[u8]) -> Result<()> {
    let mut child = Command::new("pbcopy")
        .stdin(Stdio::piped())
        .spawn()
        .context("Failed to spawn pbcopy")?;

    let mut stdin = child.stdin.take().context("Failed to open pbcopy stdin")?;
    stdin.write_all(bytes).await?;
    drop(stdin);

    let status = child.wait().await?;
    if !status.success() {
        bail!("pbcopy failed with status {}", status);
    }
    Ok(())
}

async fn download_volume_file_by_id(
    volume_id: &str,
    path: &str,
    local_destination: Option<String>,
) -> Result<String> {
    let mut client = ModalClient::connect().await?;
    let bytes = client
        .volumes()
        .get_file_by_id(volume_id, path, VolumeDownloadOptions::default())
        .await?;

    let mut dest = local_destination.map(PathBuf::from).unwrap_or_else(|| {
        Path::new(path)
            .file_name()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("download"))
    });

    if dest.to_str() == Some("-") {
        bail!("Downloading to stdout is not supported in TUI.");
    }

    if dest.exists() && dest.is_dir() {
        let name = Path::new(path)
            .file_name()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("download"));
        dest = dest.join(name);
    }

    if dest.exists() {
        bail!("File '{}' already exists.", dest.display());
    }

    let mut file = tokio::fs::File::create(&dest)
        .await
        .with_context(|| format!("Failed to create file: {}", dest.display()))?;
    file.write_all(&bytes).await?;
    Ok(dest.display().to_string())
}

async fn download_volume_directory_by_id(
    volume_id: &str,
    path: &str,
    local_destination: Option<String>,
) -> Result<String> {
    if local_destination.as_deref() == Some("-") {
        bail!("Downloading to stdout is not supported in TUI.");
    }

    let local_root = match local_destination {
        Some(dest) => PathBuf::from(dest),
        None => std::env::current_dir().context("resolve current directory")?,
    };

    if local_root.exists() && !local_root.is_dir() {
        bail!(
            "Local destination '{}' is not a directory.",
            local_root.display()
        );
    }

    if !local_root.exists() {
        tokio::fs::create_dir_all(&local_root)
            .await
            .with_context(|| {
                format!(
                    "Failed to create local destination directory {}",
                    local_root.display()
                )
            })?;
    }

    let mut client = ModalClient::connect().await?;
    let entries = client
        .volumes()
        .list_files(volume_id, path, VolumeListFilesOptions::recursive())
        .await?;

    let remote_root = normalize_remote_root(path);

    for entry in entries {
        if entry.file_type.is_dir() {
            continue;
        }

        let relative = relative_remote_path(&remote_root, &entry.path);
        if relative.is_empty() {
            continue;
        }

        let local_path = local_root.join(Path::new(&relative));
        if local_path.exists() {
            bail!("File '{}' already exists.", local_path.display());
        }

        if let Some(parent) = local_path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .with_context(|| format!("Failed to create directory {}", parent.display()))?;
        }

        let bytes = client
            .volumes()
            .get_file_by_id(volume_id, &entry.path, VolumeDownloadOptions::default())
            .await?;

        let mut file = tokio::fs::File::create(&local_path)
            .await
            .with_context(|| format!("Failed to create file: {}", local_path.display()))?;
        file.write_all(&bytes).await?;
    }

    Ok(local_root.display().to_string())
}

async fn fetch_tunnels(sandbox_id: &str) -> Result<Vec<TunnelRow>> {
    let mut client = ModalClient::connect().await?;
    let sandbox = client.sandboxes().from_id(sandbox_id).await?;
    let tunnels_map = client.sandboxes().tunnels(&sandbox, 2.0).await?;

    let mut tunnels: Vec<_> = tunnels_map.values().cloned().collect();
    tunnels.sort_by_key(|t| t.container_port);

    let rows = tunnels
        .into_iter()
        .map(|t| TunnelRow {
            container_port: t.container_port,
            host: t.host,
            port: t.port,
            unencrypted_host: t.unencrypted_host,
            unencrypted_port: t.unencrypted_port,
        })
        .collect();

    Ok(rows)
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
        return PathBuf::from_slash(format!("/{}", entry_path));
    }

    base.join(PathBuf::from_slash(entry_path))
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "/".to_string())
}

fn normalize_remote_root(remote_path: &str) -> String {
    if remote_path == "/" {
        "/".to_string()
    } else {
        remote_path.trim_end_matches('/').to_string()
    }
}

fn relative_remote_path(remote_root: &str, full_path: &str) -> String {
    if remote_root == "/" {
        return full_path.trim_start_matches('/').to_string();
    }

    let stripped = full_path.strip_prefix(remote_root).unwrap_or(full_path);
    stripped.trim_start_matches('/').to_string()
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
