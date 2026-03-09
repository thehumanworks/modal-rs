use std::env;
use std::path::PathBuf;
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};
use modal_rs::ModalClient;
use serde_json::Value;
use uuid::Uuid;

const TEST_APP_ENV: &str = "MODALRS_CLI_IMAGE_TEST_APP";

#[tokio::test]
#[ignore = "requires live Modal credentials and network access"]
async fn image_build() -> Result<()> {
    let modalrs_bin = modalrs_bin()?;
    let app_name = test_app_name();
    let mut built_image_id = None;

    let test_result = async {
        let build_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "image",
                "build",
                "--app",
                app_name.as_str(),
                "--debian-slim",
                "--add-python",
                "3.11",
                "--run",
                "python3 --version",
                "--json",
                "--force-build",
            ],
        )?;

        let image_id = parse_built_image_id(&build_output)?;
        assert!(
            image_id.starts_with("im-"),
            "expected image id, got {image_id}"
        );
        built_image_id = Some(image_id);
        Ok::<(), anyhow::Error>(())
    }
    .await;

    if let Some(image_id) = built_image_id.as_deref() {
        cleanup_image(image_id).await?;
    }

    test_result
}

#[tokio::test]
#[ignore = "requires live Modal credentials and network access"]
async fn shell_from_built_image() -> Result<()> {
    let modalrs_bin = modalrs_bin()?;
    let app_name = test_app_name();
    let sandbox_name = format!("modalrs-image-shell-{}", Uuid::new_v4().simple());

    let mut built_image_id = None;
    let mut sandbox_id = None;

    let test_result = async {
        let build_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "image",
                "build",
                "--app",
                app_name.as_str(),
                "--from",
                "python:3.12-slim",
                "--run",
                "python --version",
                "--json",
                "--force-build",
            ],
        )?;
        let image_id = parse_built_image_id(&build_output)?;
        built_image_id = Some(image_id.clone());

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
                "sandbox",
                "shell",
                created_id.as_str(),
                "--cmd",
                "python --version",
                "--pty",
                "false",
            ],
        )?;
        assert!(
            shell_output.contains("Python"),
            "expected python version output, got {:?}",
            shell_output
        );

        Ok::<(), anyhow::Error>(())
    }
    .await;

    if let Some(sandbox_id) = sandbox_id.as_deref() {
        cleanup_sandbox(&modalrs_bin, sandbox_id).await?;
    }
    if let Some(image_id) = built_image_id.as_deref() {
        cleanup_image(image_id).await?;
    }

    test_result
}

fn modalrs_bin() -> Result<PathBuf> {
    let bin = env!("CARGO_BIN_EXE_modalrs");
    Ok(PathBuf::from(bin))
}

fn test_app_name() -> String {
    env::var(TEST_APP_ENV)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| format!("modalrs-image-test-{}", Uuid::new_v4().simple()))
}

fn parse_built_image_id(stdout: &str) -> Result<String> {
    let payload: Value =
        serde_json::from_str(stdout).context("failed to parse JSON from image build command")?;
    payload
        .get("image_id")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(ToOwned::to_owned)
        .ok_or_else(|| anyhow!("image build JSON did not contain image_id: {stdout:?}"))
}

fn parse_created_sandbox_id(stdout: &str) -> Result<String> {
    stdout
        .split_whitespace()
        .find(|token| token.starts_with("sb-"))
        .map(ToOwned::to_owned)
        .ok_or_else(|| anyhow!("could not parse sandbox ID from output: {stdout:?}"))
}

async fn cleanup_image(image_id: &str) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    client
        .image()
        .delete(image_id)
        .await
        .with_context(|| format!("failed to delete image {image_id}"))?;
    Ok(())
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

fn command_string(modalrs_bin: &PathBuf, args: &[&str]) -> String {
    format!("{} {}", modalrs_bin.display(), args.join(" "))
}
