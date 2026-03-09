use std::env;
use std::path::PathBuf;
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};
use modal_rs::{ModalClient, SandboxListOptions};
use serde_json::Value;
use uuid::Uuid;

const TEST_APP_ENV: &str = "MODALRS_CLI_SSH_TEST_APP";
const TEST_IMAGE_ID_ENV: &str = "MODALRS_CLI_SSH_TEST_IMAGE_ID";

#[tokio::test]
#[ignore = "requires live Modal credentials, an existing app fixture, and a resolvable image id"]
async fn shell_attach_existing_sandbox() -> Result<()> {
    let modalrs_bin = modalrs_bin()?;
    let app_name = test_app_name()?;
    let image_id = test_image_id()?;
    let sandbox_name = format!("modalrs-cli-shell-attach-{}", Uuid::new_v4().simple());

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
            ],
        )?;
        let created_id = parse_created_sandbox_id(&create_output)?;
        sandbox_id = Some(created_id.clone());

        let shell_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "shell",
                created_id.as_str(),
                "--cmd",
                "printf shell-attach-ok",
                "--pty=false",
            ],
        )?;
        assert!(
            shell_output.contains("shell-attach-ok"),
            "expected shell output token, got {:?}",
            shell_output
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
#[ignore = "requires live Modal credentials, an existing app fixture, and a resolvable image id"]
async fn shell_launch_new_sandbox() -> Result<()> {
    let modalrs_bin = modalrs_bin()?;
    let app_name = test_app_name()?;
    let image_id = test_image_id()?;
    let sandbox_name = format!("modalrs-cli-shell-launch-{}", Uuid::new_v4().simple());

    let shell_result = run_modalrs(
        &modalrs_bin,
        &[
            "--color",
            "never",
            "shell",
            image_id.as_str(),
            "--app",
            app_name.as_str(),
            "--name",
            sandbox_name.as_str(),
            "--cmd",
            "printf shell-launch-ok",
            "--pty=false",
        ],
    );

    let cleanup_result = cleanup_sandbox_by_name(&sandbox_name).await;

    match (shell_result, cleanup_result) {
        (Ok(output), Ok(())) => {
            assert!(
                output.contains("shell-launch-ok"),
                "expected shell output token, got {:?}",
                output
            );
            Ok(())
        }
        (Err(shell_err), Ok(())) => Err(shell_err),
        (Ok(_), Err(cleanup_err)) => Err(cleanup_err),
        (Err(shell_err), Err(cleanup_err)) => {
            Err(shell_err.context(format!("cleanup also failed: {cleanup_err:#}")))
        }
    }
}

fn modalrs_bin() -> Result<PathBuf> {
    let bin = env!("CARGO_BIN_EXE_modalrs");
    Ok(PathBuf::from(bin))
}

fn test_app_name() -> Result<String> {
    env::var(TEST_APP_ENV).with_context(|| {
        format!(
            "{TEST_APP_ENV} must point to an existing Modal app so shell live tests can avoid leaking app fixtures"
        )
    })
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

async fn cleanup_sandbox_by_name(sandbox_name: &str) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let sandboxes = client
        .sandbox()
        .list(SandboxListOptions {
            app_id: None,
            environment_name: None,
            include_finished: false,
            before_timestamp: None,
            tags: Vec::new(),
        })
        .await?;

    for sandbox in sandboxes {
        if sandbox.name.as_deref() == Some(sandbox_name)
            && let Ok(handle) = client.sandbox().from_id(&sandbox.id).await
        {
            let _ = handle.terminate(&mut client).await;
        }
    }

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

fn command_string(modalrs_bin: &PathBuf, args: &[&str]) -> String {
    let joined = args.join(" ");
    format!("{} {}", modalrs_bin.display(), joined)
}
