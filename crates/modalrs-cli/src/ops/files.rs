use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use uuid::Uuid;
use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadFile {
    pub remote_path: String,
    pub data: Vec<u8>,
}

impl UploadFile {
    pub fn new(remote_path: impl Into<String>, data: Vec<u8>) -> Self {
        Self {
            remote_path: remote_path.into(),
            data,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadFile {
    pub relative_path: String,
    pub data: Vec<u8>,
}

impl DownloadFile {
    pub fn new(relative_path: impl Into<String>, data: Vec<u8>) -> Self {
        Self {
            relative_path: relative_path.into(),
            data,
        }
    }
}

pub fn collect_upload_files(local_path: &Path, remote_path: &str) -> Result<Vec<UploadFile>> {
    if local_path.is_file() {
        let bytes = fs::read(local_path)
            .with_context(|| format!("failed to read {}", local_path.display()))?;
        let target = remote_target_for_file(local_path, remote_path);
        return Ok(vec![UploadFile::new(target, bytes)]);
    }
    if !local_path.is_dir() {
        return Err(anyhow!(
            "{} is not a file or directory",
            local_path.display()
        ));
    }

    let mut files = Vec::new();
    for path in walk_files(local_path)? {
        let bytes =
            fs::read(&path).with_context(|| format!("failed to read {}", path.display()))?;
        let relative = path
            .strip_prefix(local_path)
            .with_context(|| format!("failed to relativize {}", path.display()))?;
        let target = join_remote(remote_path, &relative.to_string_lossy().replace('\\', "/"));
        files.push(UploadFile::new(target, bytes));
    }
    Ok(files)
}

pub fn walk_files(root: &Path) -> Result<Vec<PathBuf>> {
    if !root.is_dir() {
        return Err(anyhow!("{} is not a directory", root.display()));
    }

    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        let mut entries = fs::read_dir(&path)
            .with_context(|| format!("failed to read {}", path.display()))?
            .collect::<std::result::Result<Vec<_>, _>>()
            .with_context(|| format!("failed to read {}", path.display()))?;
        entries.sort_by_key(|entry| entry.path());
        entries.reverse();
        for entry in entries {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.is_file() {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

pub fn remote_target_for_file(local_path: &Path, remote_path: &str) -> String {
    if remote_path.ends_with('/') || remote_path == "/" {
        let name = local_path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("upload.bin");
        join_remote(remote_path, name)
    } else {
        remote_path.to_string()
    }
}

pub fn join_remote(base: &str, suffix: &str) -> String {
    let base = if base.is_empty() { "/" } else { base };
    let base = base.trim_end_matches('/');
    if suffix.is_empty() {
        return if base.is_empty() {
            "/".to_string()
        } else {
            base.to_string()
        };
    }
    if base.is_empty() {
        format!("/{}", suffix.trim_start_matches('/'))
    } else {
        format!("{}/{}", base, suffix.trim_start_matches('/'))
    }
}

pub fn normalize_remote_path(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return "/".to_string();
    }

    let with_root = if trimmed.starts_with('/') {
        trimmed.to_string()
    } else {
        format!("/{trimmed}")
    };
    if with_root.len() == 1 {
        with_root
    } else {
        with_root.trim_end_matches('/').to_string()
    }
}

pub fn relative_remote_path(root: &str, child: &str) -> String {
    let root = normalize_remote_path(root);
    let child = normalize_remote_path(child);
    if root == "/" {
        return child.trim_start_matches('/').to_string();
    }
    if child == root {
        return Path::new(child.trim_start_matches('/'))
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("download.bin")
            .to_string();
    }

    let prefix = format!("{}/", root.trim_end_matches('/'));
    if let Some(stripped) = child.strip_prefix(&prefix) {
        return stripped.to_string();
    }

    child.trim_start_matches('/').to_string()
}

pub fn is_stdout_destination(destination: &Path) -> bool {
    destination.as_os_str() == "-"
}

pub fn write_stdout(bytes: &[u8]) -> Result<()> {
    let mut stdout = io::stdout().lock();
    stdout.write_all(bytes)?;
    stdout.flush()?;
    Ok(())
}

pub fn write_local_output(path: &Path, bytes: &[u8], overwrite: bool) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    if path.exists() && !overwrite {
        return Err(anyhow!("{} already exists (use --force)", path.display()));
    }

    let tmp = temporary_sibling_path(path);
    fs::write(&tmp, bytes).with_context(|| format!("failed to write {}", tmp.display()))?;

    if path.exists() {
        if path.is_dir() {
            let _ = fs::remove_file(&tmp);
            return Err(anyhow!("{} is a directory", path.display()));
        }
        fs::remove_file(path).with_context(|| format!("failed to remove {}", path.display()))?;
    }

    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err)
            .with_context(|| format!("failed to move {} to {}", tmp.display(), path.display()));
    }
    Ok(())
}

pub fn write_downloaded_tree(
    destination: &Path,
    files: &[DownloadFile],
    overwrite: bool,
) -> Result<()> {
    if destination.exists() {
        if !overwrite {
            return Err(anyhow!(
                "{} already exists (use --force)",
                destination.display()
            ));
        }
        if destination.is_dir() {
            fs::remove_dir_all(destination)
                .with_context(|| format!("failed to remove {}", destination.display()))?;
        } else {
            fs::remove_file(destination)
                .with_context(|| format!("failed to remove {}", destination.display()))?;
        }
    }

    fs::create_dir_all(destination)
        .with_context(|| format!("failed to create {}", destination.display()))?;

    for file in files {
        let relative = sanitize_relative_path(&file.relative_path)?;
        let target = destination.join(relative);
        write_local_output(&target, &file.data, true)?;
    }
    Ok(())
}

pub fn write_zip_archive(path: &Path, files: &[DownloadFile], overwrite: bool) -> Result<()> {
    if path.exists() && !overwrite {
        return Err(anyhow!("{} already exists (use --force)", path.display()));
    }
    if path.exists() && path.is_dir() {
        return Err(anyhow!("{} is a directory", path.display()));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }

    let tmp = temporary_sibling_path(path);
    let file =
        fs::File::create(&tmp).with_context(|| format!("failed to create {}", tmp.display()))?;
    let mut writer = zip::ZipWriter::new(file);
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .unix_permissions(0o644);

    let mut sorted = files.to_vec();
    sorted.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    for entry in sorted {
        let relative = sanitize_relative_path(&entry.relative_path)?;
        let zip_path = relative.to_string_lossy().replace('\\', "/");
        writer
            .start_file(zip_path, options)
            .context("failed to start zip file entry")?;
        writer
            .write_all(&entry.data)
            .context("failed to write zip file entry")?;
    }
    writer.finish().context("failed to finalize zip archive")?;

    if path.exists() {
        fs::remove_file(path).with_context(|| format!("failed to remove {}", path.display()))?;
    }
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err)
            .with_context(|| format!("failed to move {} to {}", tmp.display(), path.display()));
    }
    Ok(())
}

fn sanitize_relative_path(path: &str) -> Result<PathBuf> {
    if path.trim().is_empty() {
        return Err(anyhow!("relative path cannot be empty"));
    }
    let candidate = Path::new(path);
    if candidate.is_absolute() {
        return Err(anyhow!("absolute relative path is not allowed: {path}"));
    }

    let mut clean = PathBuf::new();
    for component in candidate.components() {
        match component {
            Component::CurDir => continue,
            Component::Normal(part) => clean.push(part),
            Component::ParentDir => {
                return Err(anyhow!("path traversal is not allowed: {path}"));
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(anyhow!("absolute path is not allowed: {path}"));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(anyhow!("relative path cannot be empty"));
    }
    Ok(clean)
}

fn temporary_sibling_path(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .map(OsString::from)
        .unwrap_or_else(|| OsString::from("output"));
    parent.join(format!(
        ".{}.{}.tmp",
        file_name.to_string_lossy(),
        Uuid::new_v4()
    ))
}

#[cfg(test)]
mod tests {
    use super::{
        DownloadFile, UploadFile, collect_upload_files, is_stdout_destination, join_remote,
        normalize_remote_path, relative_remote_path, remote_target_for_file, walk_files,
        write_downloaded_tree, write_local_output, write_zip_archive,
    };
    use std::fs;
    use std::io::Read;
    use std::path::{Path, PathBuf};
    use uuid::Uuid;

    #[test]
    fn join_remote_handles_root_and_suffixes() {
        assert_eq!(join_remote("/", "foo.txt"), "/foo.txt");
        assert_eq!(join_remote("/data/", "foo.txt"), "/data/foo.txt");
        assert_eq!(
            join_remote("/data", "nested/bar.txt"),
            "/data/nested/bar.txt"
        );
    }

    #[test]
    fn remote_target_uses_directory_semantics_for_trailing_slash() {
        let path = Path::new("/tmp/example.txt");
        assert_eq!(remote_target_for_file(path, "/"), "/example.txt");
        assert_eq!(remote_target_for_file(path, "/dump/"), "/dump/example.txt");
        assert_eq!(remote_target_for_file(path, "/exact.txt"), "/exact.txt");
    }

    #[test]
    fn normalize_and_relative_remote_paths_are_consistent() {
        assert_eq!(normalize_remote_path(""), "/");
        assert_eq!(normalize_remote_path("foo/bar/"), "/foo/bar");
        assert_eq!(
            relative_remote_path("/data", "/data/dir/file.txt"),
            "dir/file.txt"
        );
        assert_eq!(relative_remote_path("/", "/tmp/file.txt"), "tmp/file.txt");
    }

    #[test]
    fn collect_upload_files_recurses_local_directories() {
        let root = temp_dir("upload");
        let nested = root.join("nested");
        fs::create_dir_all(&nested).unwrap();
        fs::write(root.join("a.txt"), b"a").unwrap();
        fs::write(nested.join("b.txt"), b"b").unwrap();

        let files = collect_upload_files(&root, "/remote").unwrap();
        assert_eq!(
            files,
            vec![
                UploadFile::new("/remote/a.txt", b"a".to_vec()),
                UploadFile::new("/remote/nested/b.txt", b"b".to_vec())
            ]
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn walk_files_returns_sorted_files() {
        let root = temp_dir("walk");
        let nested = root.join("nested");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("c.txt"), b"c").unwrap();
        fs::write(root.join("b.txt"), b"b").unwrap();
        fs::write(root.join("a.txt"), b"a").unwrap();

        let files = walk_files(&root).unwrap();
        let rel = files
            .into_iter()
            .map(|path| {
                path.strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .to_string()
            })
            .collect::<Vec<_>>();
        assert_eq!(rel, vec!["a.txt", "b.txt", "nested/c.txt"]);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn write_local_output_rejects_overwrite_without_force() {
        let root = temp_dir("overwrite");
        let target = root.join("target.txt");
        fs::write(&target, b"existing").unwrap();

        let err = write_local_output(&target, b"new", false).unwrap_err();
        assert!(err.to_string().contains("already exists"));

        write_local_output(&target, b"new", true).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn write_downloaded_tree_rejects_path_traversal() {
        let root = temp_dir("tree");
        let err = write_downloaded_tree(
            &root.join("out"),
            &[DownloadFile::new("../escape.txt", b"bad".to_vec())],
            true,
        )
        .unwrap_err();
        assert!(err.to_string().contains("path traversal"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn write_zip_archive_packs_relative_paths() {
        let root = temp_dir("zip");
        let zip_path = root.join("archive.zip");
        write_zip_archive(
            &zip_path,
            &[DownloadFile::new("nested/file.txt", b"payload".to_vec())],
            true,
        )
        .unwrap();

        let file = fs::File::open(&zip_path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        assert_eq!(archive.len(), 1);
        let mut entry = archive.by_name("nested/file.txt").unwrap();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, b"payload");

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn stdout_destination_only_matches_dash() {
        assert!(is_stdout_destination(Path::new("-")));
        assert!(!is_stdout_destination(Path::new("./-")));
    }

    fn temp_dir(prefix: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("modalrs-cli-{prefix}-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        root
    }
}
