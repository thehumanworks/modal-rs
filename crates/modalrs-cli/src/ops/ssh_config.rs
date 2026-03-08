use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use modal_rs::SandboxSshInfo;

const BLOCK_START_PREFIX: &str = "# >>> modalrs sandbox ssh ";
const BLOCK_START_SUFFIX: &str = " >>>";
const BLOCK_END_PREFIX: &str = "# <<< modalrs sandbox ssh ";
const BLOCK_END_SUFFIX: &str = " <<<";

#[derive(Debug, Clone, Default)]
pub struct ModalSshConfigOptions {
    pub identity_file: Option<String>,
    pub send_env_keys: Vec<String>,
}

pub fn upsert_modal_sandbox_ssh_entry_with_options(
    sandbox_id: &str,
    ssh_info: &SandboxSshInfo,
    options: &ModalSshConfigOptions,
) -> Result<()> {
    let config_path = ssh_config_path()?;
    let existing = read_ssh_config(&config_path)?;
    let updated = upsert_modal_entry_text(&existing, sandbox_id, ssh_info, options);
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

pub fn list_managed_modal_sandbox_ids() -> Result<Vec<String>> {
    let config_path = ssh_config_path()?;
    let existing = read_ssh_config(&config_path)?;
    Ok(managed_sandbox_ids(&existing))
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

fn upsert_modal_entry_text(
    contents: &str,
    sandbox_id: &str,
    ssh_info: &SandboxSshInfo,
    options: &ModalSshConfigOptions,
) -> String {
    let (without_entry, _) = remove_modal_entry_text(contents, sandbox_id);
    append_modal_entry(&without_entry, sandbox_id, ssh_info, options)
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

fn append_modal_entry(
    contents: &str,
    sandbox_id: &str,
    ssh_info: &SandboxSshInfo,
    options: &ModalSshConfigOptions,
) -> String {
    let mut updated = contents.to_string();
    if !updated.is_empty() && !updated.ends_with('\n') {
        updated.push('\n');
    }
    if !updated.is_empty() && !updated.ends_with("\n\n") {
        updated.push('\n');
    }
    updated.push_str(&render_modal_entry(sandbox_id, ssh_info, options));
    updated
}

fn render_modal_entry(
    sandbox_id: &str,
    ssh_info: &SandboxSshInfo,
    options: &ModalSshConfigOptions,
) -> String {
    let mut lines = vec![
        start_marker_line(sandbox_id),
        format!("Host {} {}", ssh_info.host, modal_alias(sandbox_id)),
        format!("  HostName {}", ssh_info.host),
        format!("  Port {}", ssh_info.port),
    ];
    if let Some(identity_file) = options.identity_file.as_deref()
        && !identity_file.trim().is_empty()
    {
        lines.push(format!("  IdentityFile {}", identity_file.trim()));
    }
    lines.push("  StrictHostKeyChecking accept-new".to_string());
    lines.push("  User root".to_string());
    if !options.send_env_keys.is_empty() {
        lines.push(format!("  SendEnv {}", options.send_env_keys.join(" ")));
    }
    lines.push(end_marker_line(sandbox_id));
    lines.push(String::new());
    format!("{}\n", lines.join("\n"))
}

fn managed_sandbox_ids(contents: &str) -> Vec<String> {
    let lines: Vec<&str> = contents.split_inclusive('\n').collect();
    let mut ids = Vec::new();
    let mut index = 0;

    while index < lines.len() {
        let Some(sandbox_id) = parse_start_marker(lines[index]) else {
            index += 1;
            continue;
        };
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
        if found_end && !ids.iter().any(|existing: &String| existing == sandbox_id) {
            ids.push(sandbox_id.to_string());
        }
    }

    ids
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

    use super::{
        ModalSshConfigOptions, cleanup_modal_entries_text, managed_sandbox_ids,
        remove_modal_entry_text, upsert_modal_entry_text,
    };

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
            &ModalSshConfigOptions {
                identity_file: Some("~/.ssh/id_ed25519".to_string()),
                send_env_keys: vec!["GITHUB_TOKEN".to_string(), "GH_TOKEN".to_string()],
            },
        );

        assert!(updated.contains("Host r1.modal.host sb-123.modal.host"));
        assert!(updated.contains("HostName r1.modal.host"));
        assert!(updated.contains("Port 22000"));
        assert!(updated.contains("IdentityFile ~/.ssh/id_ed25519"));
        assert!(updated.contains("SendEnv GITHUB_TOKEN GH_TOKEN"));
        assert!(updated.contains("User root"));
    }

    #[test]
    fn upsert_modal_entry_replaces_existing_block_for_same_sandbox() {
        let first = upsert_modal_entry_text(
            "",
            "sb-123",
            &sandbox_ssh_info("r1.modal.host", 22000),
            &ModalSshConfigOptions::default(),
        );
        let second = upsert_modal_entry_text(
            &first,
            "sb-123",
            &sandbox_ssh_info("r2.modal.host", 23000),
            &ModalSshConfigOptions::default(),
        );

        assert_eq!(second.matches("modalrs sandbox ssh sb-123").count(), 2);
        assert!(second.contains("HostName r2.modal.host"));
        assert!(second.contains("Port 23000"));
        assert!(!second.contains("HostName r1.modal.host"));
    }

    #[test]
    fn remove_modal_entry_deletes_only_target_sandbox_block() {
        let config = upsert_modal_entry_text(
            &upsert_modal_entry_text(
                "",
                "sb-1",
                &sandbox_ssh_info("r1.modal.host", 22000),
                &ModalSshConfigOptions::default(),
            ),
            "sb-2",
            &sandbox_ssh_info("r2.modal.host", 23000),
            &ModalSshConfigOptions::default(),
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
            &upsert_modal_entry_text(
                base,
                "sb-1",
                &sandbox_ssh_info("r1.modal.host", 22000),
                &ModalSshConfigOptions::default(),
            ),
            "sb-2",
            &sandbox_ssh_info("r2.modal.host", 23000),
            &ModalSshConfigOptions::default(),
        );

        let (updated, removed) = cleanup_modal_entries_text(&config);
        assert_eq!(removed, 2);
        assert!(updated.contains("Host *.modal.host"));
        assert!(!updated.contains("sb-1.modal.host"));
        assert!(!updated.contains("sb-2.modal.host"));
    }

    #[test]
    fn managed_sandbox_ids_discovers_all_complete_blocks() {
        let config = upsert_modal_entry_text(
            &upsert_modal_entry_text(
                "",
                "sb-1",
                &sandbox_ssh_info("r1.modal.host", 22000),
                &ModalSshConfigOptions::default(),
            ),
            "sb-2",
            &sandbox_ssh_info("r2.modal.host", 23000),
            &ModalSshConfigOptions::default(),
        );

        assert_eq!(
            managed_sandbox_ids(&config),
            vec!["sb-1".to_string(), "sb-2".to_string()]
        );
    }
}
