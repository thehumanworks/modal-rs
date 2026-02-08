use std::path::PathBuf;

use anyhow::bail;
use modal_rs::{ModalClient, Sandbox, SandboxExecOptions};

use crate::git::LocalRepoState;

/// Write `data` to `remote_path` inside the sandbox via its filesystem API.
pub async fn write_file_to_sandbox(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    remote_path: &str,
    data: &[u8],
) -> anyhow::Result<()> {
    let mut fs = sandbox.filesystem(client).await?;
    let mut file = fs.open(remote_path, "w+").await?;
    file.write(data).await?;
    file.flush().await?;
    file.close().await?;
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
    use ignore::WalkBuilder;
    use path_slash::PathBufExt;

    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    for result in WalkBuilder::new(&cwd).hidden(false).build() {
        let entry = match result {
            Ok(e) => e,
            Err(_) => continue,
        };
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let rel = entry.path().strip_prefix(&cwd).unwrap_or(entry.path());
        let remote_path = PathBuf::from(&workdir)
            .join(rel)
            .to_slash_lossy()
            .to_string();
        let data = match std::fs::read(entry.path()) {
            Ok(d) => d,
            Err(_) => continue,
        };
        entries.push((remote_path, data));
    }

    for (remote_path, data) in &entries {
        write_file_to_sandbox(&mut client, &sandbox, remote_path, data).await?;
    }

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
}
