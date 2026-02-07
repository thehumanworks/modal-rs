use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Result, bail};
use ignore::WalkBuilder;
use modal_rs::sandbox_filesystem::join_ls_entry;
use modal_rs::{
    AppOptions, Image, ModalClient, SandboxFilesystem, SandboxOptions, SystemErrorCode,
};
use path_slash::PathExt;

const DEFAULT_IMAGE_ID: &str = "im-WvQtea3MvL6X7KP65Rtv3n";
const READ_CHUNK_SIZE: u32 = 16 * 1024 * 1024;

#[tokio::test]
#[ignore]
async fn sandbox_filesystem_roundtrip() -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = resolve_environment(&mut client).await?;

    let app = client
        .app()
        .from_name(
            "modalrs-sandbox-fs-test",
            &environment,
            AppOptions::create_if_missing(),
        )
        .await?;
    let image = Image::from_id(DEFAULT_IMAGE_ID);
    let sandbox = client
        .sandboxes()
        .create(&app, &image, SandboxOptions::default())
        .await?;

    let sandbox_id = sandbox.id().to_string();
    let result = async {
        let mut fs = client.sandboxes().filesystem(&sandbox).await?;
        let source = create_temp_dir("sandbox-fs-src");
        write_file(&source.join("root.txt"), b"root");
        write_file(&source.join("nested/child.txt"), b"child");

        let remote_root = format!("/tmp/modalrs-fs-test-{}", unique_suffix());
        upload_dir(&mut fs, &source, &remote_root).await?;

        let dest = create_temp_dir("sandbox-fs-dest");
        download_dir(&mut fs, &remote_root, &dest).await?;

        compare_dirs(&source, &dest)?;

        let _ = std::fs::remove_dir_all(&source);
        let _ = std::fs::remove_dir_all(&dest);
        Ok(())
    }
    .await;

    if let Err(err) = client.sandboxes().terminate(&sandbox).await {
        eprintln!("Failed to terminate sandbox {}: {}", sandbox_id, err);
    }

    result
}

async fn resolve_environment(client: &mut ModalClient) -> Result<String> {
    if let Some(env) = client.environment() {
        return Ok(env.to_string());
    }

    let environments = client.environments().list().await?;
    let mut names: Vec<String> = environments
        .into_iter()
        .map(|item| item.name)
        .filter(|name| !name.trim().is_empty())
        .collect();
    names.sort();
    names.dedup();

    match names.as_slice() {
        [] => bail!(
            "No environment specified and none found. Set MODAL_ENVIRONMENT to run this test."
        ),
        [only] => Ok(only.clone()),
        _ => bail!(
            "Multiple environments found ({}). Set MODAL_ENVIRONMENT to run this test.",
            names.join(", ")
        ),
    }
}

async fn upload_dir(
    fs: &mut SandboxFilesystem,
    local_root: &Path,
    remote_root: &str,
) -> Result<()> {
    fs.mkdir(remote_root, true).await?;
    let files = collect_local_files(local_root)?;

    for (path, rel) in files {
        let remote_path = join_remote(remote_root, &rel);
        if let Some(parent) = remote_parent(&remote_path) {
            fs.mkdir(&parent, true).await?;
        }
        let data = std::fs::read(&path)?;
        let mut file = fs.open(&remote_path, "w").await?;
        file.write(&data).await?;
        file.flush().await?;
        file.close().await?;
    }

    Ok(())
}

async fn download_dir(
    fs: &mut SandboxFilesystem,
    remote_root: &str,
    local_root: &Path,
) -> Result<()> {
    let remote_root = normalize_remote_dir(remote_root);
    std::fs::create_dir_all(local_root)?;
    let mut pending = vec![remote_root.clone()];

    while let Some(dir) = pending.pop() {
        let entries = fs.ls(&dir).await?;
        for entry in entries {
            let child = join_ls_entry(&dir, &entry);
            match fs.open(&child, "r").await {
                Ok(mut file) => {
                    let rel = relative_remote_path(&remote_root, &child);
                    if rel.is_empty() {
                        file.close().await?;
                        continue;
                    }
                    let local_path = local_root.join(&rel);
                    if let Some(parent) = local_path.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    let data = read_remote_file(&mut file).await?;
                    std::fs::write(&local_path, data)?;
                    file.close().await?;
                }
                Err(modal_rs::Error::SandboxFilesystem { code, .. })
                    if code == SystemErrorCode::Isdir =>
                {
                    pending.push(child);
                }
                Err(err) => return Err(err.into()),
            }
        }
    }

    Ok(())
}

async fn read_remote_file(file: &mut modal_rs::SandboxFile) -> Result<Vec<u8>> {
    let mut output = Vec::new();
    loop {
        let chunk = file.read(Some(READ_CHUNK_SIZE)).await?;
        if chunk.is_empty() {
            break;
        }
        output.extend_from_slice(&chunk);
    }
    Ok(output)
}

fn collect_local_files(root: &Path) -> Result<Vec<(PathBuf, String)>> {
    let walker = WalkBuilder::new(root)
        .hidden(false)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .ignore(false)
        .parents(true)
        .build();

    let mut files = Vec::new();
    for result in walker {
        let entry = result?;
        if entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
            continue;
        }
        let path = entry.into_path();
        let rel = path.strip_prefix(root).map_err(|_| {
            anyhow::anyhow!("path {} is not under {}", path.display(), root.display())
        })?;
        let rel = rel.to_slash_lossy().into_owned();
        files.push((path, rel));
    }

    Ok(files)
}

fn compare_dirs(source: &Path, dest: &Path) -> Result<()> {
    let files = collect_local_files(source)?;
    for (path, rel) in files {
        let dest_path = dest.join(rel);
        let source_bytes = std::fs::read(&path)?;
        let dest_bytes = std::fs::read(&dest_path)?;
        if source_bytes != dest_bytes {
            bail!("File contents differ for {}", path.display());
        }
    }
    Ok(())
}

fn join_remote(base: &str, rel: &str) -> String {
    if base == "/" {
        format!("/{}", rel.trim_start_matches('/'))
    } else {
        format!(
            "{}/{}",
            base.trim_end_matches('/'),
            rel.trim_start_matches('/')
        )
    }
}

fn remote_parent(path: &str) -> Option<String> {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() || trimmed == "/" {
        return None;
    }
    let (parent, _) = trimmed.rsplit_once('/')?;
    if parent.is_empty() {
        Some("/".to_string())
    } else {
        Some(parent.to_string())
    }
}

fn normalize_remote_dir(path: &str) -> String {
    if path == "/" {
        "/".to_string()
    } else {
        path.trim_end_matches('/').to_string()
    }
}

fn relative_remote_path(remote_root: &str, full_path: &str) -> String {
    if remote_root == "/" {
        return full_path.trim_start_matches('/').to_string();
    }
    let stripped = full_path.strip_prefix(remote_root).unwrap_or(full_path);
    stripped.trim_start_matches('/').to_string()
}

fn create_temp_dir(prefix: &str) -> PathBuf {
    let mut dir = std::env::temp_dir();
    dir.push(format!("modalrs-{prefix}-{}", unique_suffix()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn write_file(path: &Path, contents: &[u8]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create parent dir");
    }
    std::fs::write(path, contents).expect("write file");
}

fn unique_suffix() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let pid = std::process::id();
    format!("{}-{}", pid, nanos)
}
