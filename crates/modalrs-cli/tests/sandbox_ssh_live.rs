use std::env;
use std::path::PathBuf;
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};
use modal_rs::ModalClient;
use serde_json::Value;
use uuid::Uuid;

const TEST_APP_ENV: &str = "MODALRS_CLI_SSH_TEST_APP";
const TEST_PUBKEY_ENV: &str = "MODALRS_CLI_SSH_TEST_PUBKEY";
const TEST_IMAGE_ID_ENV: &str = "MODALRS_CLI_SSH_TEST_IMAGE_ID";
const TEST_SECRET_ENV: &str = "MODALRS_CLI_SSH_TEST_SECRET";

#[tokio::test]
#[ignore = "requires live Modal credentials, agpy, and an existing app fixture"]
async fn sandbox_ssh_subcommand_starts_tunnel_and_cleans_up() -> Result<()> {
    let modalrs_bin = modalrs_bin()?;
    let app_name = test_app_name()?;
    let pubkey = test_pubkey_path()?;
    let image_id = test_image_id()?;
    let sandbox_name = format!("modalrs-cli-ssh-{}", Uuid::new_v4().simple());

    let mut sandbox_id = None;
    let test_result = async {
        let create_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "sandbox",
                "create",
                "--app",
                app_name.as_str(),
                "--image-id",
                image_id.as_str(),
                "--name",
                sandbox_name.as_str(),
                "--unencrypted-port",
                "22",
            ],
        )?;
        let created_id = parse_created_sandbox_id(&create_output)?;
        sandbox_id = Some(created_id.clone());

        let ssh_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "sandbox",
                "ssh",
                created_id.as_str(),
                "--pubkey",
                pubkey
                    .to_str()
                    .ok_or_else(|| anyhow!("pubkey path is not valid UTF-8"))?,
            ],
        )?;
        let ssh_command = ssh_output.trim();
        assert!(
            ssh_command.starts_with("ssh "),
            "expected ssh command, got {:?}",
            ssh_output
        );
        assert!(
            ssh_command.contains("root@"),
            "expected root host target in ssh command, got {:?}",
            ssh_output
        );
        assert!(
            ssh_command.contains(" -p "),
            "expected port in ssh command, got {:?}",
            ssh_output
        );

        Ok::<(), anyhow::Error>(())
    }
    .await;

    if let Some(sandbox_id) = sandbox_id.as_deref() {
        cleanup_sandbox(&modalrs_bin, sandbox_id).await?;
    }

    test_result
}

#[tokio::test]
#[ignore = "requires live Modal credentials, an existing app fixture, and a resolvable Modal secret"]
async fn sandbox_create_with_secret_and_tunnels_sendenv_output() -> Result<()> {
    let modalrs_bin = modalrs_bin()?;
    let app_name = test_app_name()?;
    let pubkey = test_pubkey_path()?;
    let image_id = test_image_id()?;
    let secret_name = test_secret_name()?;
    let sandbox_name = format!("modalrs-cli-tunnels-{}", Uuid::new_v4().simple());

    let mut sandbox_id = None;
    let test_result = async {
        let create_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "sandbox",
                "create",
                "--app",
                app_name.as_str(),
                "--image-id",
                image_id.as_str(),
                "--name",
                sandbox_name.as_str(),
                "--secret",
                secret_name.as_str(),
                "--pubkey",
                pubkey
                    .to_str()
                    .ok_or_else(|| anyhow!("pubkey path is not valid UTF-8"))?,
            ],
        )?;
        let created_id = parse_created_sandbox_id(&create_output)?;
        sandbox_id = Some(created_id.clone());

        let tunnels_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "sandbox",
                "tunnels",
                created_id.as_str(),
                "--env-key",
                "GITHUB_TOKEN",
                "--identity-file",
                "~/.ssh/id_ed25519",
                "--no-add-ssh-config",
            ],
        )?;
        let first_line = tunnels_output.lines().next().unwrap_or_default();
        assert!(
            first_line.starts_with("ssh "),
            "expected ssh command first, got {:?}",
            tunnels_output
        );
        assert!(
            first_line.contains("-o SendEnv=GITHUB_TOKEN"),
            "expected SendEnv option, got {:?}",
            first_line
        );
        assert!(
            first_line.contains("-i ~/.ssh/id_ed25519"),
            "expected identity file option, got {:?}",
            first_line
        );

        Ok::<(), anyhow::Error>(())
    }
    .await;

    if let Some(sandbox_id) = sandbox_id.as_deref() {
        cleanup_sandbox(&modalrs_bin, sandbox_id).await?;
    }

    test_result
}

fn modalrs_bin() -> Result<PathBuf> {
    let bin = env!("CARGO_BIN_EXE_modalrs");
    Ok(PathBuf::from(bin))
}

fn test_app_name() -> Result<String> {
    env::var(TEST_APP_ENV).with_context(|| {
        format!(
            "{TEST_APP_ENV} must point to an existing Modal app so the live SSH test can avoid leaking app fixtures"
        )
    })
}

fn test_pubkey_path() -> Result<PathBuf> {
    if let Ok(path) = env::var(TEST_PUBKEY_ENV) {
        let path = PathBuf::from(path);
        ensure_file_exists(&path, TEST_PUBKEY_ENV)?;
        return Ok(path);
    }

    let home = dirs::home_dir().ok_or_else(|| anyhow!("could not determine HOME directory"))?;
    for candidate in [
        home.join(".ssh/id_ed25519.pub"),
        home.join(".ssh/id_rsa.pub"),
    ] {
        if candidate.is_file() {
            return Ok(candidate);
        }
    }

    bail!(
        "no default SSH public key found; set {TEST_PUBKEY_ENV} to a PATH_OR_URL compatible public key"
    );
}

fn test_image_id() -> Result<String> {
    if let Ok(image_id) = env::var(TEST_IMAGE_ID_ENV) {
        let image_id = image_id.trim().to_string();
        if image_id.is_empty() {
            bail!("{TEST_IMAGE_ID_ENV} cannot be empty");
        }
        return Ok(image_id);
    }

    let output = Command::new("agpy")
        .args(["i", "id", "--codex"])
        .output()
        .context("failed to run `agpy i id --codex`")?;
    if !output.status.success() {
        bail!(
            "`agpy i id --codex` failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }

    let payload: Value = serde_json::from_slice(&output.stdout)
        .context("failed to parse JSON from `agpy i id --codex`")?;
    payload
        .get("image_id")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(ToOwned::to_owned)
        .ok_or_else(|| anyhow!("`agpy i id --codex` JSON did not contain image_id"))
}

fn test_secret_name() -> Result<String> {
    env::var(TEST_SECRET_ENV).with_context(|| {
        format!("{TEST_SECRET_ENV} must name an existing Modal secret in the target environment")
    })
}

async fn cleanup_sandbox(modalrs_bin: &PathBuf, sandbox_id: &str) -> Result<()> {
    let cli_cleanup = run_modalrs(
        modalrs_bin,
        &["--color", "never", "sandbox", "terminate", sandbox_id],
    );
    if cli_cleanup.is_ok() {
        return Ok(());
    }

    let mut client = ModalClient::connect().await?;
    let sandbox = client.sandbox().from_id(sandbox_id).await?;
    sandbox
        .terminate(&mut client)
        .await
        .with_context(|| format!("failed to terminate sandbox {sandbox_id}"))?;
    Ok(())
}

fn run_modalrs(modalrs_bin: &PathBuf, args: &[&str]) -> Result<String> {
    let output = Command::new(modalrs_bin)
        .args(args)
        .output()
        .with_context(|| format!("failed to run `{}`", command_string(modalrs_bin, args)))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if !output.status.success() {
        bail!(
            "`{}` failed with status {}.\nstdout:\n{}\nstderr:\n{}",
            command_string(modalrs_bin, args),
            output
                .status
                .code()
                .map(|code| code.to_string())
                .unwrap_or_else(|| "signal".to_string()),
            stdout.trim(),
            stderr.trim()
        );
    }

    Ok(stdout)
}

fn parse_created_sandbox_id(stdout: &str) -> Result<String> {
    stdout
        .split_whitespace()
        .find(|token| token.starts_with("sb-"))
        .map(ToOwned::to_owned)
        .ok_or_else(|| anyhow!("could not parse sandbox ID from output: {:?}", stdout))
}

fn ensure_file_exists(path: &PathBuf, env_name: &str) -> Result<()> {
    if path.is_file() {
        return Ok(());
    }
    bail!(
        "{env_name} points to {}, which does not exist",
        path.display()
    );
}

fn command_string(modalrs_bin: &PathBuf, args: &[&str]) -> String {
    let joined = args.join(" ");
    format!("{} {}", modalrs_bin.display(), joined)
}
