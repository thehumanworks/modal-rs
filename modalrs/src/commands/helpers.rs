use anyhow::{Context, Result, bail};
use ignore::WalkBuilder;
use modal_rs::VolumeUploadFile;
use path_slash::PathExt;
use std::collections::HashSet;
use std::ffi::OsString;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::Path;

use crate::commands::output::OutputStyle;

pub fn confirm_or_bail(yes: bool, warning: &str) -> Result<()> {
    if yes {
        return Ok(());
    }

    let stdin = io::stdin();
    let is_tty = stdin.is_terminal();
    let mut stdin = stdin.lock();
    let mut stderr = io::stderr();

    confirm_with_io(warning, &mut stdin, &mut stderr, is_tty)
}

fn confirm_with_io<R: BufRead, W: Write>(
    warning: &str,
    stdin: &mut R,
    stderr: &mut W,
    is_tty: bool,
) -> Result<()> {
    let style = OutputStyle::stderr();
    writeln!(stderr, "{}", style.warning(warning))?;

    if !is_tty {
        writeln!(stderr, "{}", style.subtle("Use --yes to confirm."))?;
        bail!("Confirmation required");
    }

    write!(stderr, "{}", style.section("Proceed? [y/N]: "))?;
    stderr.flush()?;

    let mut input = String::new();
    stdin.read_line(&mut input)?;
    let input = input.trim().to_ascii_lowercase();
    if input == "y" || input == "yes" {
        return Ok(());
    }

    bail!("Confirmation required");
}

#[derive(Debug, Clone)]
pub struct UploadCollectOptions {
    pub allow_empty: bool,
    pub exclude_names: Vec<String>,
    pub respect_gitignore: bool,
}

impl Default for UploadCollectOptions {
    fn default() -> Self {
        Self {
            allow_empty: false,
            exclude_names: Vec::new(),
            respect_gitignore: true,
        }
    }
}

impl UploadCollectOptions {
    pub fn allow_empty(mut self, allow_empty: bool) -> Self {
        self.allow_empty = allow_empty;
        self
    }

    pub fn with_exclude_names<I, S>(mut self, names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.exclude_names.extend(names.into_iter().map(Into::into));
        self
    }

    pub fn respect_gitignore(mut self, respect_gitignore: bool) -> Self {
        self.respect_gitignore = respect_gitignore;
        self
    }
}

pub async fn collect_upload_files(root: &Path, base_remote: &str) -> Result<Vec<VolumeUploadFile>> {
    collect_upload_files_with_options(root, base_remote, UploadCollectOptions::default()).await
}

pub async fn collect_upload_files_with_options(
    root: &Path,
    base_remote: &str,
    options: UploadCollectOptions,
) -> Result<Vec<VolumeUploadFile>> {
    let base_remote = normalize_remote_base(base_remote);
    let root = root.to_path_buf();
    let root_for_filter = root.clone();
    let exclude_names: HashSet<OsString> = options
        .exclude_names
        .into_iter()
        .map(OsString::from)
        .collect();

    let mut walker = WalkBuilder::new(&root);
    walker.hidden(false).ignore(false).parents(true);
    if options.respect_gitignore {
        walker.git_ignore(true).git_global(true).git_exclude(true);
    } else {
        walker
            .git_ignore(false)
            .git_global(false)
            .git_exclude(false);
    }
    let walker = walker.filter_entry(move |entry| {
        if entry.path() == root_for_filter {
            return true;
        }
        if exclude_names.is_empty() {
            return true;
        }
        if exclude_names.contains(entry.file_name())
            && entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false)
        {
            return false;
        }
        true
    });
    let walker = walker.build();

    let mut files = Vec::new();
    for result in walker {
        let entry = result.context("walk directory")?;
        if entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
            continue;
        }
        let path = entry.into_path();
        let rel = path
            .strip_prefix(&root)
            .with_context(|| format!("path {} is not under {}", path.display(), root.display()))?;
        let rel = rel.to_slash_lossy();
        let remote = if base_remote.is_empty() {
            rel.to_string()
        } else if base_remote == "/" {
            format!("/{}", rel)
        } else {
            format!("{}/{}", base_remote, rel)
        };
        let data = tokio::fs::read(&path)
            .await
            .with_context(|| format!("read file {}", path.display()))?;

        let mut upload = VolumeUploadFile::new(remote, data);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = tokio::fs::metadata(&path)
                .await
                .with_context(|| format!("read metadata {}", path.display()))?
                .permissions()
                .mode();
            upload = upload.with_mode(mode);
        }

        files.push(upload);
    }

    if files.is_empty() {
        if options.allow_empty {
            return Ok(files);
        }
        bail!("No files found to upload in {}", root.display());
    }

    Ok(files)
}

fn normalize_remote_base(base_remote: &str) -> String {
    let cleaned = base_remote.trim().replace('\\', "/");
    if cleaned.is_empty() {
        return String::new();
    }
    if !cleaned.is_empty() && cleaned.chars().all(|ch| ch == '/') {
        return "/".to_string();
    }
    let trimmed = cleaned.trim_end_matches('/');
    if trimmed.starts_with('/') {
        let collapsed = trimmed.trim_start_matches('/');
        if collapsed.is_empty() {
            return "/".to_string();
        }
        return format!("/{}", collapsed);
    }
    trimmed.to_string()
}

#[cfg(test)]
mod tests {
    use super::{
        UploadCollectOptions, collect_upload_files, collect_upload_files_with_options,
        confirm_with_io,
    };
    use std::io::Cursor;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn create_temp_dir(prefix: &str) -> PathBuf {
        let mut dir = std::env::temp_dir();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let pid = std::process::id();
        dir.push(format!("modalrs-{prefix}-{pid}-{nanos}"));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn write_file(path: &Path, contents: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent dir");
        }
        std::fs::write(path, contents).expect("write file");
    }

    #[test]
    fn confirm_accepts_yes() {
        let mut input = Cursor::new(b"y\n");
        let mut output = Vec::new();

        let result = confirm_with_io("Warning: test", &mut input, &mut output, true);

        assert!(result.is_ok());
        let output_str = String::from_utf8(output).expect("utf8 output");
        assert!(output_str.contains("Warning: test"));
        assert!(output_str.contains("Proceed? [y/N]:"));
    }

    #[test]
    fn confirm_rejects_no() {
        let mut input = Cursor::new(b"n\n");
        let mut output = Vec::new();

        let err = confirm_with_io("Warning: test", &mut input, &mut output, true)
            .expect_err("expected confirmation error");

        assert!(format!("{err}").contains("Confirmation required"));
    }

    #[test]
    fn confirm_fails_fast_without_tty() {
        let mut input = Cursor::new(b"y\n");
        let mut output = Vec::new();

        let err = confirm_with_io("Warning: test", &mut input, &mut output, false)
            .expect_err("expected confirmation error");

        assert!(format!("{err}").contains("Confirmation required"));
        let output_str = String::from_utf8(output).expect("utf8 output");
        assert!(output_str.contains("Warning: test"));
        assert!(output_str.contains("Use --yes to confirm."));
    }

    #[tokio::test]
    async fn collect_upload_files_respects_gitignore() {
        let root = create_temp_dir("collect-upload-files");
        write_file(
            &root.join(".gitignore"),
            ".venv/\n__pycache__/\n*.bin\ntarget/\nnode_modules/\nignored.log\n",
        );
        write_file(&root.join("root.txt"), "root");
        write_file(&root.join("subdir/nested.txt"), "nested");
        write_file(&root.join(".git/HEAD"), "ref: refs/heads/main\n");
        write_file(&root.join(".venv/pyvenv.cfg"), "ignored");
        write_file(&root.join("__pycache__/module.cpython-311.pyc"), "ignored");
        write_file(&root.join("target/ignored.txt"), "ignored");
        write_file(&root.join("node_modules/ignored.txt"), "ignored");
        write_file(&root.join("data.bin"), "ignored");
        write_file(&root.join("ignored.log"), "ignored");

        let files = collect_upload_files(&root, "").await.expect("files");
        let mut paths: Vec<String> = files
            .iter()
            .map(|file| file.path.replace('\\', "/"))
            .collect();
        paths.sort();

        assert!(paths.contains(&".git/HEAD".to_string()));
        assert!(paths.contains(&"root.txt".to_string()));
        assert!(paths.contains(&"subdir/nested.txt".to_string()));
        assert!(!paths.contains(&".venv/pyvenv.cfg".to_string()));
        assert!(!paths.contains(&"__pycache__/module.cpython-311.pyc".to_string()));
        assert!(!paths.contains(&"target/ignored.txt".to_string()));
        assert!(!paths.contains(&"node_modules/ignored.txt".to_string()));
        assert!(!paths.contains(&"data.bin".to_string()));
        assert!(!paths.contains(&"ignored.log".to_string()));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn collect_upload_files_with_excludes_skips_named_dirs() {
        let root = create_temp_dir("collect-upload-files-excludes");
        write_file(&root.join(".git/HEAD"), "ref: refs/heads/main\n");
        write_file(&root.join("target/ignored.txt"), "ignored");
        write_file(&root.join("subdir/target"), "not ignored");
        write_file(&root.join("keep.txt"), "keep");

        let options = UploadCollectOptions::default().with_exclude_names([".git", "target"]);
        let files = collect_upload_files_with_options(&root, "", options)
            .await
            .expect("files");
        let mut paths: Vec<String> = files
            .iter()
            .map(|file| file.path.replace('\\', "/"))
            .collect();
        paths.sort();

        assert!(paths.contains(&"keep.txt".to_string()));
        assert!(paths.contains(&"subdir/target".to_string()));
        assert!(!paths.contains(&".git/HEAD".to_string()));
        assert!(!paths.contains(&"target/ignored.txt".to_string()));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn collect_upload_files_preserves_leading_slash_base() {
        let root = create_temp_dir("collect-upload-files-remote-base");
        write_file(&root.join("file.txt"), "data");

        let options = UploadCollectOptions::default();
        let files = collect_upload_files_with_options(&root, "/workdir/", options.clone())
            .await
            .expect("files");
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path.replace('\\', "/"), "/workdir/file.txt");

        let files = collect_upload_files_with_options(&root, "/", options.clone())
            .await
            .expect("files");
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path.replace('\\', "/"), "/file.txt");

        let files = collect_upload_files_with_options(&root, r"\\workdir\\", options)
            .await
            .expect("files");
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path.replace('\\', "/"), "/workdir/file.txt");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn collect_upload_files_allow_empty_returns_empty() {
        let root = create_temp_dir("collect-upload-files-empty");
        write_file(&root.join("target/ignored.txt"), "ignored");

        let options = UploadCollectOptions::default()
            .with_exclude_names(["target"])
            .allow_empty(true);
        let files = collect_upload_files_with_options(&root, "", options)
            .await
            .expect("files");

        assert!(files.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
