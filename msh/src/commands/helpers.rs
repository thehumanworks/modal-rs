use anyhow::{Context, Result, bail};
use ignore::WalkBuilder;
use modal_rs::VolumeUploadFile;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::Path;
use tokio::task::JoinSet;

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
    writeln!(stderr, "{warning}")?;

    if !is_tty {
        writeln!(stderr, "Use --yes to confirm.")?;
        bail!("Confirmation required");
    }

    write!(stderr, "Proceed? [y/N]: ")?;
    stderr.flush()?;

    let mut input = String::new();
    stdin.read_line(&mut input)?;
    let input = input.trim().to_ascii_lowercase();
    if input == "y" || input == "yes" {
        return Ok(());
    }

    bail!("Confirmation required");
}

pub async fn collect_upload_files(root: &Path, base_remote: &str) -> Result<Vec<VolumeUploadFile>> {
    let walker = WalkBuilder::new(root)
        .hidden(false)
        .git_ignore(true)
        .filter_entry(|e| e.file_name() != ".git")
        .build();

    let mut join_set = JoinSet::new();
    // We need to collect paths first because WalkBuilder is not Send and cannot be used across await points easily if we were to iterate and spawn.
    // Actually JoinSet::spawn takes a future.
    // But the iterator yields results.
    
    let mut found_any = false;

    for result in walker {
        let entry = result.context("walk directory")?;
        if entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
            continue;
        }
        found_any = true;
        let path = entry.into_path();
        let root = root.to_path_buf();
        let base_remote = base_remote.to_string();

        join_set.spawn(async move {
            let rel = path
                .strip_prefix(&root)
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

            let data = tokio::fs::read(&path).await.with_context(|| format!("read file {}", path.display()))?;
            Ok::<_, anyhow::Error>(VolumeUploadFile::new(remote, data))
        });
    }

    if !found_any {
         bail!("No files found to upload in {}", root.display());
    }

    let mut files = Vec::new();
    while let Some(res) = join_set.join_next().await {
        files.push(res??);
    }
    
    if files.is_empty() {
        bail!("No files found to upload in {}", root.display());
    }

    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::confirm_with_io;
    use std::io::Cursor;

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
}
