use std::path::Path;
use std::process::Command;

pub struct LocalRepoState {
    pub remote_url: String,
    pub branch: String,
    pub user_name: String,
    pub user_email: String,
    pub dirty_patch: Option<Vec<u8>>,
    pub ahead_patches: Option<Vec<u8>>,
}

/// Run a git command in `cwd` and return trimmed stdout, or `None` on failure.
fn git_output(cwd: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Detect local git repo state. Returns `None` if not inside a git repo or if
/// essential info (remote URL, branch) cannot be determined.
pub fn detect_repo_state(cwd: &Path, include_local_changes: bool) -> Option<LocalRepoState> {
    // Confirm we are inside a git work tree.
    let is_git = git_output(cwd, &["rev-parse", "--is-inside-work-tree"])?;
    if is_git != "true" {
        return None;
    }

    let remote_url = git_output(cwd, &["remote", "get-url", "origin"])?;
    if remote_url.is_empty() {
        return None;
    }

    let branch = git_output(cwd, &["branch", "--show-current"]).unwrap_or_default();
    if branch.is_empty() {
        return None; // detached HEAD -- not supported for clone-by-branch
    }

    // User identity (fallback chain mirrors modalrs).
    let user_name = git_output(cwd, &["config", "user.name"])
        .or_else(|| std::env::var("GIT_AUTHOR_NAME").ok())
        .or_else(|| std::env::var("GIT_COMMITTER_NAME").ok())
        .or_else(|| std::env::var("USER").ok())
        .unwrap_or_else(|| "asi".to_string());

    let user_email = git_output(cwd, &["config", "user.email"])
        .or_else(|| std::env::var("GIT_AUTHOR_EMAIL").ok())
        .or_else(|| std::env::var("GIT_COMMITTER_EMAIL").ok())
        .unwrap_or_else(|| "asi@local".to_string());

    let (dirty_patch, ahead_patches) = if include_local_changes {
        // Uncommitted changes (staged + unstaged).
        let dirty = Command::new("git")
            .args(["diff", "HEAD"])
            .current_dir(cwd)
            .output()
            .ok()
            .and_then(|o| {
                if o.status.success() && !o.stdout.is_empty() {
                    Some(o.stdout)
                } else {
                    None
                }
            });

        // Commits ahead of upstream.
        let ahead = git_output(cwd, &["rev-list", "--count", "@{upstream}..HEAD"])
            .and_then(|count_str| count_str.parse::<u32>().ok())
            .and_then(|count| {
                if count == 0 {
                    return None;
                }
                let output = Command::new("git")
                    .args(["format-patch", "--stdout", "@{upstream}..HEAD"])
                    .current_dir(cwd)
                    .output()
                    .ok()?;
                if output.status.success() && !output.stdout.is_empty() {
                    Some(output.stdout)
                } else {
                    None
                }
            });

        (dirty, ahead)
    } else {
        (None, None)
    };

    Some(LocalRepoState {
        remote_url,
        branch,
        user_name,
        user_email,
        dirty_patch,
        ahead_patches,
    })
}
