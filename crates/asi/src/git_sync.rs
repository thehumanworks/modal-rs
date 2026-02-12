use anyhow::{anyhow, Context, Result};
use std::path::Path;
use std::process::Command;

/// Creates a git archive (tar format) of the HEAD commit.
/// This ensures we respect .gitignore and only sync tracked files.
pub fn create_archive(path: &Path) -> Result<Vec<u8>> {
    // Check if git repo
    if !path.join(".git").exists() {
        return Err(anyhow!("Current directory is not a git repository"));
    }

    let output = Command::new("git")
        .current_dir(path)
        .args(&["archive", "--format=tar", "HEAD"])
        .output()
        .context("Failed to create git archive")?;

    if !output.status.success() {
        return Err(anyhow!(
            "Git archive failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }

    Ok(output.stdout)
}
