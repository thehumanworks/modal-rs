use std::path::{Path, PathBuf};

use anyhow::bail;
use modal_rs::{Error as ModalError, ModalClient, Sandbox, SandboxExecOptions, SystemErrorCode};

use crate::git::LocalRepoState;

fn remote_parent_dir(remote_path: &str) -> Option<&str> {
    let trimmed = remote_path.trim_end_matches('/');
    if trimmed.is_empty() || trimmed == "/" {
        return None;
    }
    let (parent, _) = trimmed.rsplit_once('/')?;
    if parent.is_empty() {
        Some("/")
    } else {
        Some(parent)
    }
}

async fn mkdir_p(fs: &mut modal_rs::SandboxFilesystem, path: &str) -> anyhow::Result<()> {
    match fs.mkdir(path, true).await {
        Ok(()) => Ok(()),
        Err(ModalError::SandboxFilesystem {
            code: SystemErrorCode::Exist,
            ..
        }) => Ok(()),
        Err(err) => Err(err.into()),
    }
}

async fn write_file_to_fs(
    fs: &mut modal_rs::SandboxFilesystem,
    remote_path: &str,
    data: &[u8],
) -> anyhow::Result<()> {
    let mut file = fs.open(remote_path, "w+").await?;
    file.write(data).await?;
    file.flush().await?;
    file.close().await?;
    Ok(())
}

#[derive(Debug, Clone)]
struct UploadEntry {
    local_path: PathBuf,
    remote_path: String,
}

fn collect_upload_entries(cwd: &Path, workdir: &str) -> Vec<UploadEntry> {
    use std::ffi::OsStr;

    use ignore::WalkBuilder;
    use path_slash::PathBufExt;

    let mut entries: Vec<UploadEntry> = Vec::new();
    for result in WalkBuilder::new(cwd)
        .hidden(false)
        .filter_entry(|e| e.file_name() != OsStr::new(".git"))
        .build()
    {
        let entry = match result {
            Ok(e) => e,
            Err(_) => continue,
        };
        if entry.file_name() == OsStr::new(".git") {
            continue;
        }
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }

        let rel = entry.path().strip_prefix(cwd).unwrap_or(entry.path());
        let remote_path = PathBuf::from(workdir)
            .join(rel)
            .to_slash_lossy()
            .to_string();
        entries.push(UploadEntry {
            local_path: entry.path().to_path_buf(),
            remote_path,
        });
    }

    // Deterministic ordering.
    entries.sort_by(|a, b| a.remote_path.cmp(&b.remote_path));
    entries
}

fn required_remote_dirs(entries: &[UploadEntry]) -> Vec<String> {
    use std::collections::BTreeSet;

    let mut dirs: BTreeSet<String> = BTreeSet::new();
    for entry in entries {
        if let Some(parent) = remote_parent_dir(&entry.remote_path)
            && parent != "/"
        {
            dirs.insert(parent.to_string());
        }
    }
    dirs.into_iter().collect()
}

/// Write `data` to `remote_path` inside the sandbox via its filesystem API.
pub async fn write_file_to_sandbox(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    remote_path: &str,
    data: &[u8],
) -> anyhow::Result<()> {
    let mut fs = sandbox.filesystem(client).await?;
    if let Some(parent) = remote_parent_dir(remote_path)
        && parent != "/"
    {
        mkdir_p(&mut fs, parent).await?;
    }
    write_file_to_fs(&mut fs, remote_path, data).await?;
    Ok(())
}

/// Generate a single bash script that configures git and clones the repo.
pub fn generate_setup_script(
    repo: &LocalRepoState,
    workdir: &str,
    has_github_token: bool,
) -> String {
    let workdir = workdir.replace('\'', "'\\''");
    let mut script = String::from("#!/bin/bash\nset -euo pipefail\n\n");

    // Git identity.
    script.push_str(&format!(
        "git config --global user.name '{}'\n",
        repo.user_name.replace('\'', "'\\''")
    ));
    script.push_str(&format!(
        "git config --global user.email '{}'\n",
        repo.user_email.replace('\'', "'\\''")
    ));
    script.push_str("git config --global safe.directory '*'\n\n");

    // Credential helper for private repos (only when GITHUB_TOKEN is available).
    if has_github_token {
        script.push_str(
            "git config --global credential.https://github.com.helper \\\n  \
             '!f() { echo username=x-access-token; echo \"password=$GITHUB_TOKEN\"; }; f'\n",
        );
        script.push_str("git config --global url.https://github.com/.insteadOf git@github.com:\n");
        script.push_str(
            "git config --global url.https://github.com/.insteadOf ssh://git@github.com/\n\n",
        );
    }

    // Clone.
    script.push_str(&format!("mkdir -p '{}'\n", workdir));
    script.push_str(&format!(
        "git clone --single-branch --branch '{}' '{}' '{}'\n",
        repo.branch.replace('\'', "'\\''"),
        repo.remote_url.replace('\'', "'\\''"),
        workdir,
    ));

    script
}

/// Generate a bash script that applies ahead and/or dirty patches.
pub fn generate_patch_script(workdir: &str, has_ahead: bool, has_dirty: bool) -> String {
    let mut script = String::from("#!/bin/bash\nset -euo pipefail\n\n");
    script.push_str(&format!("cd '{}'\n\n", workdir.replace('\'', "'\\''")));

    if has_ahead {
        script.push_str(
            "# Apply unpushed commits\n\
             if [ -f /tmp/ahead.patch ]; then\n    \
             git am /tmp/ahead.patch\n\
             fi\n\n",
        );
    }

    if has_dirty {
        script.push_str(
            "# Apply uncommitted changes\n\
             if [ -f /tmp/dirty.patch ]; then\n    \
             git apply /tmp/dirty.patch\n\
             fi\n",
        );
    }

    script
}

/// Clone the repo inside the sandbox, then apply patches.
///
/// Assumes `$GITHUB_TOKEN` is already available in the sandbox environment
/// (injected as a sandbox-level secret during creation) when private repo
/// access is needed.
pub async fn setup_sandbox_repo(
    mut client: ModalClient,
    sandbox: Sandbox,
    repo: &LocalRepoState,
    workdir: &str,
    has_github_token: bool,
) -> anyhow::Result<()> {
    // Write setup script.
    let setup_script = generate_setup_script(repo, workdir, has_github_token);
    write_file_to_sandbox(
        &mut client,
        &sandbox,
        "/tmp/setup.sh",
        setup_script.as_bytes(),
    )
    .await?;

    // Write patch files if present.
    let has_ahead = repo.ahead_patches.is_some();
    let has_dirty = repo.dirty_patch.is_some();

    if let Some(ref ahead) = repo.ahead_patches {
        write_file_to_sandbox(&mut client, &sandbox, "/tmp/ahead.patch", ahead).await?;
    }
    if let Some(ref dirty) = repo.dirty_patch {
        write_file_to_sandbox(&mut client, &sandbox, "/tmp/dirty.patch", dirty).await?;
    }

    // Execute setup script (git config + clone).
    // $GITHUB_TOKEN is available from the sandbox-level secret if present.
    let exec_opts = SandboxExecOptions::new(vec!["bash", "/tmp/setup.sh"]);
    let result = sandbox.exec(&mut client, exec_opts).await?;
    if !result.exit_status.is_success() {
        let stderr = result
            .stderr
            .map(|b| String::from_utf8_lossy(&b).to_string())
            .unwrap_or_default();
        bail!("setup.sh failed: {stderr}");
    }

    // Apply patches if any.
    if has_ahead || has_dirty {
        let patch_script = generate_patch_script(workdir, has_ahead, has_dirty);
        write_file_to_sandbox(
            &mut client,
            &sandbox,
            "/tmp/apply-patches.sh",
            patch_script.as_bytes(),
        )
        .await?;

        let patch_result = sandbox
            .exec(
                &mut client,
                SandboxExecOptions::new(vec!["bash", "/tmp/apply-patches.sh"]),
            )
            .await?;
        if !patch_result.exit_status.is_success() {
            let stderr = patch_result
                .stderr
                .map(|b| String::from_utf8_lossy(&b).to_string())
                .unwrap_or_default();
            eprintln!("Warning: patch application failed (repo left at clean clone): {stderr}");
        }
    }

    Ok(())
}

/// Walk CWD respecting `.gitignore` and upload all files into the sandbox.
pub async fn upload_cwd_to_sandbox(
    mut client: ModalClient,
    sandbox: Sandbox,
    cwd: PathBuf,
    workdir: String,
) -> anyhow::Result<()> {
    use futures_util::{StreamExt, TryStreamExt};

    let entries = collect_upload_entries(&cwd, &workdir);

    // Resolve a single filesystem task id and pre-create all required directories.
    let mut fs = sandbox.filesystem(&mut client).await?;
    for dir in required_remote_dirs(&entries) {
        mkdir_p(&mut fs, &dir).await?;
    }

    let concurrency = std::cmp::max(4, num_cpus::get());
    futures_util::stream::iter(entries)
        .map(|entry| {
            let mut fs = fs.clone();
            async move {
                let data = match tokio::fs::read(&entry.local_path).await {
                    Ok(data) => data,
                    Err(_) => return Ok::<_, anyhow::Error>(()),
                };
                write_file_to_fs(&mut fs, &entry.remote_path, &data).await?;
                Ok::<_, anyhow::Error>(())
            }
        })
        .buffer_unordered(concurrency)
        .try_for_each(|_| async { Ok(()) })
        .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_script_creates_workdir_before_clone() {
        let repo = LocalRepoState {
            remote_url: "https://example.com/repo.git".to_string(),
            branch: "main".to_string(),
            user_name: "user".to_string(),
            user_email: "user@example.com".to_string(),
            dirty_patch: None,
            ahead_patches: None,
        };

        let workdir = "/tmp/asi/nested/repo";
        let script = generate_setup_script(&repo, workdir, false);

        let mkdir_line = format!("mkdir -p '{}'\n", workdir);
        let mkdir_pos = script.find(&mkdir_line).expect("mkdir line missing");
        let clone_pos = script.find("git clone ").expect("git clone line missing");

        assert!(
            mkdir_pos < clone_pos,
            "expected mkdir to appear before git clone"
        );
    }

    #[test]
    fn remote_parent_dir_handles_edge_cases() {
        assert_eq!(remote_parent_dir("file.txt"), None);
        assert_eq!(remote_parent_dir("dir/file.txt"), Some("dir"));
        assert_eq!(remote_parent_dir("/file.txt"), Some("/"));
        assert_eq!(remote_parent_dir("/a/b/c.txt"), Some("/a/b"));
        assert_eq!(remote_parent_dir("/"), None);
        assert_eq!(remote_parent_dir(""), None);
        assert_eq!(remote_parent_dir("/a/"), Some("/"));
        assert_eq!(remote_parent_dir("/a/b/"), Some("/a"));
    }

    #[test]
    fn collect_upload_entries_excludes_dot_git_when_hidden_included() {
        use std::fs;

        let tmp = std::env::temp_dir().join(format!("asi-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(tmp.join(".git").join("objects")).expect("create .git/objects");
        fs::write(tmp.join(".git").join("config"), b"cfg").expect("write .git/config");
        fs::create_dir_all(tmp.join("submodule")).expect("create submodule dir");
        fs::write(
            tmp.join("submodule").join(".git"),
            b"gitdir: /tmp/elsewhere",
        )
        .expect("write submodule/.git file");

        fs::create_dir_all(tmp.join("src")).expect("create src");
        fs::write(tmp.join("src").join("main.rs"), b"fn main() {}\n").expect("write src/main.rs");
        fs::write(tmp.join(".hidden"), b"x").expect("write .hidden");

        let entries = collect_upload_entries(&tmp, "/work");
        let remote_paths: Vec<&str> = entries.iter().map(|e| e.remote_path.as_str()).collect();

        assert!(remote_paths.contains(&"/work/src/main.rs"));
        assert!(remote_paths.contains(&"/work/.hidden"));
        assert!(
            !remote_paths
                .iter()
                .any(|p| *p == "/work/.git" || p.contains("/.git/"))
        );
        assert!(!remote_paths.contains(&"/work/submodule/.git"));

        let dirs = required_remote_dirs(&entries);
        assert!(dirs.contains(&"/work".to_string()));
        assert!(dirs.contains(&"/work/src".to_string()));

        let _ = fs::remove_dir_all(&tmp);
    }
}
