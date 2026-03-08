use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use modal_rs::SandboxSshInfo;

const BLOCK_START_PREFIX: &str = "# >>> modalrs sandbox ssh ";
const BLOCK_START_SUFFIX: &str = " >>>";
const BLOCK_END_PREFIX: &str = "# <<< modalrs sandbox ssh ";
const BLOCK_END_SUFFIX: &str = " <<<";

pub fn upsert_modal_sandbox_ssh_entry(sandbox_id: &str, ssh_info: &SandboxSshInfo) -> Result<()> {
    let config_path = ssh_config_path()?;
    let existing = read_ssh_config(&config_path)?;
    let updated = upsert_modal_entry_text(&existing, sandbox_id, ssh_info);
    if updated != existing {
        write_ssh_config(&config_path, &updated)?;
    }
    Ok(())
}

pub fn remove_modal_sandbox_ssh_entry(sandbox_id: &str) -> Result<bool> {
    let config_path = ssh_config_path()?;
    let existing = read_ssh_config(&config_path)?;
    let (updated, removed) = remove_modal_entry_text(&existing, sandbox_id);
    if removed {
        write_ssh_config(&config_path, &updated)?;
    }
    Ok(removed)
}

pub fn cleanup_modal_sandbox_ssh_entries() -> Result<usize> {
    let config_path = ssh_config_path()?;
    let existing = read_ssh_config(&config_path)?;
    let (updated, removed) = cleanup_modal_entries_text(&existing);
    if removed > 0 {
        write_ssh_config(&config_path, &updated)?;
    }
    Ok(removed)
}

fn ssh_config_path() -> Result<PathBuf> {
    let home = dirs::home_dir().ok_or_else(|| anyhow!("could not determine HOME directory"))?;
    Ok(home.join(".ssh").join("config"))
}

fn read_ssh_config(path: &Path) -> Result<String> {
    match fs::read_to_string(path) {
        Ok(content) => Ok(content),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(String::new()),
        Err(err) => {
            Err(err).with_context(|| format!("failed to read SSH config at {}", path.display()))
        }
    }
}

fn write_ssh_config(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    fs::write(path, content).with_context(|| format!("failed to write {}", path.display()))
}

fn upsert_modal_entry_text(contents: &str, sandbox_id: &str, ssh_info: &SandboxSshInfo) -> String {
    let (without_entry, _) = remove_modal_entry_text(contents, sandbox_id);
    append_modal_entry(&without_entry, sandbox_id, ssh_info)
}

fn remove_modal_entry_text(contents: &str, sandbox_id: &str) -> (String, bool) {
    let (updated, removed) = remove_modal_entries(contents, RemoveTarget::Single(sandbox_id));
    (updated, removed > 0)
}

fn cleanup_modal_entries_text(contents: &str) -> (String, usize) {
    remove_modal_entries(contents, RemoveTarget::All)
}

enum RemoveTarget<'a> {
    Single(&'a str),
    All,
}

fn remove_modal_entries(contents: &str, target: RemoveTarget<'_>) -> (String, usize) {
    let lines: Vec<&str> = contents.split_inclusive('\n').collect();
    let mut output = String::with_capacity(contents.len());
    let mut removed = 0;
    let mut index = 0;

    while index < lines.len() {
        if let Some(sandbox_id) = parse_start_marker(lines[index]) {
            let block_start = index;
            index += 1;
            let mut found_end = false;
            while index < lines.len() {
                if is_end_marker(lines[index], sandbox_id) {
                    index += 1;
                    found_end = true;
                    break;
                }
                index += 1;
            }

            let should_remove = found_end
                && match target {
                    RemoveTarget::Single(target_id) => target_id == sandbox_id,
                    RemoveTarget::All => true,
                };
            if should_remove {
                removed += 1;
            } else {
                for line in &lines[block_start..index] {
                    output.push_str(line);
                }
            }
            continue;
        }

        output.push_str(lines[index]);
        index += 1;
    }

    (output, removed)
}

fn parse_start_marker(line: &str) -> Option<&str> {
    let trimmed = trim_line(line).trim();
    trimmed
        .strip_prefix(BLOCK_START_PREFIX)
        .and_then(|value| value.strip_suffix(BLOCK_START_SUFFIX))
}

fn is_end_marker(line: &str, sandbox_id: &str) -> bool {
    trim_line(line).trim() == end_marker_line(sandbox_id)
}

fn trim_line(line: &str) -> &str {
    line.trim_end_matches(['\n', '\r'])
}

fn append_modal_entry(contents: &str, sandbox_id: &str, ssh_info: &SandboxSshInfo) -> String {
    let mut updated = contents.to_string();
    if !updated.is_empty() && !updated.ends_with('\n') {
        updated.push('\n');
    }
    if !updated.is_empty() && !updated.ends_with("\n\n") {
        updated.push('\n');
    }
    updated.push_str(&render_modal_entry(sandbox_id, ssh_info));
    updated
}

fn render_modal_entry(sandbox_id: &str, ssh_info: &SandboxSshInfo) -> String {
    format!(
        "{start}\nHost {host} {alias}\n  HostName {host}\n  Port {port}\n  IdentityFile ~/.ssh/id_ed25519\n  StrictHostKeyChecking accept-new\n  User root\n{end}\n",
        start = start_marker_line(sandbox_id),
        alias = modal_alias(sandbox_id),
        host = ssh_info.host,
        port = ssh_info.port,
        end = end_marker_line(sandbox_id)
    )
}

fn modal_alias(sandbox_id: &str) -> String {
    format!("{sandbox_id}.modal.host")
}

fn start_marker_line(sandbox_id: &str) -> String {
    format!("{BLOCK_START_PREFIX}{sandbox_id}{BLOCK_START_SUFFIX}")
}

fn end_marker_line(sandbox_id: &str) -> String {
    format!("{BLOCK_END_PREFIX}{sandbox_id}{BLOCK_END_SUFFIX}")
}

#[cfg(test)]
mod tests {
    use modal_rs::SandboxSshInfo;

    use super::{cleanup_modal_entries_text, remove_modal_entry_text, upsert_modal_entry_text};

    fn sandbox_ssh_info(host: &str, port: u32) -> SandboxSshInfo {
        SandboxSshInfo {
            host: host.to_string(),
            port,
        }
    }

    #[test]
    fn upsert_modal_entry_appends_required_ssh_fields() {
        let updated = upsert_modal_entry_text(
            "Host gitlab.com\n  User git\n",
            "sb-123",
            &sandbox_ssh_info("r1.modal.host", 22000),
        );

        assert!(updated.contains("Host r1.modal.host sb-123.modal.host"));
        assert!(updated.contains("HostName r1.modal.host"));
        assert!(updated.contains("Port 22000"));
        assert!(updated.contains("IdentityFile ~/.ssh/id_ed25519"));
        assert!(updated.contains("User root"));
    }

    #[test]
    fn upsert_modal_entry_replaces_existing_block_for_same_sandbox() {
        let first =
            upsert_modal_entry_text("", "sb-123", &sandbox_ssh_info("r1.modal.host", 22000));
        let second =
            upsert_modal_entry_text(&first, "sb-123", &sandbox_ssh_info("r2.modal.host", 23000));

        assert_eq!(second.matches("modalrs sandbox ssh sb-123").count(), 2);
        assert!(second.contains("HostName r2.modal.host"));
        assert!(second.contains("Port 23000"));
        assert!(!second.contains("HostName r1.modal.host"));
    }

    #[test]
    fn remove_modal_entry_deletes_only_target_sandbox_block() {
        let config = upsert_modal_entry_text(
            &upsert_modal_entry_text("", "sb-1", &sandbox_ssh_info("r1.modal.host", 22000)),
            "sb-2",
            &sandbox_ssh_info("r2.modal.host", 23000),
        );

        let (updated, removed) = remove_modal_entry_text(&config, "sb-1");
        assert!(removed);
        assert!(!updated.contains("sb-1.modal.host"));
        assert!(updated.contains("sb-2.modal.host"));
    }

    #[test]
    fn cleanup_modal_entries_removes_all_managed_blocks_but_keeps_user_entries() {
        let base = "Host *.modal.host\n  User root\n";
        let config = upsert_modal_entry_text(
            &upsert_modal_entry_text(base, "sb-1", &sandbox_ssh_info("r1.modal.host", 22000)),
            "sb-2",
            &sandbox_ssh_info("r2.modal.host", 23000),
        );

        let (updated, removed) = cleanup_modal_entries_text(&config);
        assert_eq!(removed, 2);
        assert!(updated.contains("Host *.modal.host"));
        assert!(!updated.contains("sb-1.modal.host"));
        assert!(!updated.contains("sb-2.modal.host"));
    }
}
