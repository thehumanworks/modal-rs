use std::io::{self, Write};
use std::path::Path;

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use modal_rs::{
    ModalClient, VolumeCopyOptions, VolumeCreateOptions, VolumeDeleteOptions,
    VolumeDownloadOptions, VolumeFromNameOptions, VolumeListOptions, VolumeRemoveOptions,
    VolumeUploadFile, VolumeUploadOptions,
};
use walkdir::WalkDir;

use crate::commands::{env_name, helpers::confirm_or_bail};

#[derive(Args)]
pub struct VolumeArgs {
    #[command(subcommand)]
    pub command: VolumeCommands,
}

#[derive(Subcommand)]
pub enum VolumeCommands {
    /// Create a volume
    Create {
        #[arg(help = "Volume name")]
        name: String,
        #[arg(long = "fs-version", help = "VolumeFS version (1 or 2)")]
        fs_version: Option<u32>,
    },
    /// List volumes
    List {
        #[arg(long, help = "Output as JSON")]
        json: bool,
    },
    /// Delete a volume
    Delete {
        #[arg(help = "Volume name")]
        name: String,
        #[arg(long, help = "Don't error if not found")]
        allow_missing: bool,
        #[arg(short, long, help = "Skip confirmation")]
        yes: bool,
    },
    /// Download a file from a volume
    Get {
        #[arg(help = "Volume name")]
        volume_name: String,
        #[arg(help = "Remote path")]
        remote_path: String,
        #[arg(help = "Local destination (- for stdout)")]
        local_destination: Option<String>,
        #[arg(short, long, help = "Overwrite existing files")]
        force: bool,
    },
    /// Upload a file or directory to a volume
    Put {
        #[arg(help = "Volume name")]
        volume_name: String,
        #[arg(help = "Local path")]
        local_path: String,
        #[arg(help = "Remote path")]
        remote_path: Option<String>,
        #[arg(short, long, help = "Overwrite existing files")]
        force: bool,
    },
    /// Remove a file from a volume
    Rm {
        #[arg(help = "Volume name")]
        volume_name: String,
        #[arg(help = "Remote path")]
        remote_path: String,
        #[arg(short, long, help = "Recursive delete")]
        recursive: bool,
    },
    /// Copy files within a volume
    Cp {
        #[arg(help = "Volume name")]
        volume_name: String,
        #[arg(help = "Source path")]
        src: String,
        #[arg(help = "Destination path")]
        dst: String,
        #[arg(short, long, help = "Recursive copy")]
        recursive: bool,
    },
}

pub async fn run(args: VolumeArgs, env: Option<String>) -> Result<()> {
    match args.command {
        VolumeCommands::Create { name, fs_version } => create(env, &name, fs_version).await,
        VolumeCommands::List { json } => list(env, json).await,
        VolumeCommands::Delete {
            name,
            allow_missing,
            yes,
        } => delete(env, &name, allow_missing, yes).await,
        VolumeCommands::Get {
            volume_name,
            remote_path,
            local_destination,
            force,
        } => get(env, &volume_name, &remote_path, local_destination, force).await,
        VolumeCommands::Put {
            volume_name,
            local_path,
            remote_path,
            force,
        } => put(env, &volume_name, &local_path, remote_path, force).await,
        VolumeCommands::Rm {
            volume_name,
            remote_path,
            recursive,
        } => rm(env, &volume_name, &remote_path, recursive).await,
        VolumeCommands::Cp {
            volume_name,
            src,
            dst,
            recursive,
        } => cp(env, &volume_name, &src, &dst, recursive).await,
    }
}

async fn create(env: Option<String>, name: &str, version: Option<u32>) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let mut options = VolumeCreateOptions::allow_existing();
    if let Some(v) = version {
        let fs_version = match v {
            1 => modal_rs::VolumeFsVersion::V1,
            2 => modal_rs::VolumeFsVersion::V2,
            _ => bail!("Invalid volume version: {}. Use 1 or 2.", v),
        };
        options = options.with_version(fs_version);
    }

    let volume = client.volumes().create(name, &environment, options).await?;
    println!("Created volume '{}' ({})", name, volume.id());
    Ok(())
}

async fn list(env: Option<String>, json: bool) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let volumes = client
        .volumes()
        .list(&environment, VolumeListOptions::default())
        .await?;

    if json {
        let items: Vec<serde_json::Value> = volumes
            .iter()
            .map(|v| {
                serde_json::json!({
                    "id": v.id(),
                    "name": v.name(),
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&items)?);
    } else {
        if volumes.is_empty() {
            println!("No volumes found.");
            return Ok(());
        }
        for volume in &volumes {
            let name = volume.name().unwrap_or(volume.id());
            println!("{}", name);
        }
    }

    Ok(())
}

async fn delete(env: Option<String>, name: &str, allow_missing: bool, yes: bool) -> Result<()> {
    confirm_or_bail(
        yes,
        &format!("Warning: This will permanently delete volume '{}'.", name),
    )?;

    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let options = if allow_missing {
        VolumeDeleteOptions::allow_missing()
    } else {
        VolumeDeleteOptions::default()
    };

    client.volumes().delete(name, &environment, options).await?;
    println!("Deleted volume '{}'", name);
    Ok(())
}

async fn get(
    env: Option<String>,
    volume_name: &str,
    remote_path: &str,
    local_destination: Option<String>,
    force: bool,
) -> Result<()> {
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

    let to_stdout = local_destination.as_deref() == Some("-");

    if to_stdout {
        use tokio_stream::StreamExt;
        let mut stdout = io::stdout();
        while let Some(chunk) = stream.next().await {
            let data = chunk?;
            stdout.write_all(&data)?;
        }
        stdout.flush()?;
    } else {
        let dest = local_destination.unwrap_or_else(|| {
            Path::new(remote_path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("download")
                .to_string()
        });

        if Path::new(&dest).exists() && !force {
            bail!("File '{}' already exists. Use --force to overwrite.", dest);
        }

        use tokio_stream::StreamExt;
        let mut file = std::fs::File::create(&dest)
            .with_context(|| format!("Failed to create file: {}", dest))?;
        while let Some(chunk) = stream.next().await {
            let data = chunk?;
            file.write_all(&data)?;
        }
        println!("Downloaded to '{}'", dest);
    }

    Ok(())
}

async fn put(
    env: Option<String>,
    volume_name: &str,
    local_path: &str,
    remote_path: Option<String>,
    force: bool,
) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let volume = client
        .volumes()
        .from_name(volume_name, &environment, VolumeFromNameOptions::default())
        .await?;

    let local = Path::new(local_path);
    if !local.exists() {
        bail!("Local path '{}' does not exist", local_path);
    }

    let files = if local.is_dir() {
        collect_upload_files(local, remote_path.as_deref().unwrap_or(""))?
    } else {
        let data =
            std::fs::read(local).with_context(|| format!("Failed to read file: {}", local_path))?;
        let remote = remote_path.unwrap_or_else(|| {
            local
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("upload")
                .to_string()
        });
        vec![VolumeUploadFile::new(remote, data)]
    };

    let options = if force {
        VolumeUploadOptions::overwrite()
    } else {
        VolumeUploadOptions::default()
    };

    client.volumes().upload(&volume, files, options).await?;
    println!("Uploaded to volume '{}'", volume_name);
    Ok(())
}

fn collect_upload_files(root: &Path, base_remote: &str) -> Result<Vec<VolumeUploadFile>> {
    let mut files = Vec::new();

    for entry in WalkDir::new(root).follow_links(false) {
        let entry = entry.context("walk directory")?;
        if entry.file_type().is_dir() {
            continue;
        }
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .with_context(|| format!("path {} is not under {}", path.display(), root.display()))?;

        let remote = if base_remote.is_empty() {
            rel.to_string_lossy().to_string()
        } else {
            format!(
                "{}/{}",
                base_remote.trim_end_matches('/'),
                rel.to_string_lossy()
            )
        };

        let data = std::fs::read(path).with_context(|| format!("read file {}", path.display()))?;
        files.push(VolumeUploadFile::new(remote, data));
    }

    if files.is_empty() {
        bail!("No files found to upload in {}", root.display());
    }

    Ok(files)
}

async fn rm(
    env: Option<String>,
    volume_name: &str,
    remote_path: &str,
    recursive: bool,
) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let volume = client
        .volumes()
        .from_name(volume_name, &environment, VolumeFromNameOptions::default())
        .await?;

    let options = if recursive {
        VolumeRemoveOptions::recursive()
    } else {
        VolumeRemoveOptions::default()
    };

    client
        .volumes()
        .remove(&volume, remote_path, options)
        .await?;
    println!("Removed '{}' from volume '{}'", remote_path, volume_name);
    Ok(())
}

async fn cp(
    env: Option<String>,
    volume_name: &str,
    src: &str,
    dst: &str,
    recursive: bool,
) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let volume = client
        .volumes()
        .from_name(volume_name, &environment, VolumeFromNameOptions::default())
        .await?;

    let options = if recursive {
        VolumeCopyOptions::recursive()
    } else {
        VolumeCopyOptions::default()
    };

    client
        .volumes()
        .copy(&volume, vec![src.to_string()], dst.to_string(), options)
        .await?;
    println!("Copied '{}' to '{}'", src, dst);
    Ok(())
}
