use std::path::Path;

use anyhow::{Context, Result, bail};
use modal_rs::{
    ModalClient, SandboxListOptions, VolumeDeleteOptions, VolumeDownloadOptions,
    VolumeFromNameOptions, VolumeListOptions,
};
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc::UnboundedSender;
use tokio_stream::StreamExt;

use crate::commands::env_name;

use super::app::{BackendEvent, SandboxRow, VolumeRow};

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
