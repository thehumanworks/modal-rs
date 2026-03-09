use std::env;
use std::path::PathBuf;
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};
use modal_rs::ModalClient;
use modal_rs::app::AppListOptions;
use serde_json::Value;
use uuid::Uuid;

const TEST_APP_ENV: &str = "MODALRS_CLI_SSH_TEST_APP";
const TEST_IMAGE_ID_ENV: &str = "MODALRS_CLI_SSH_TEST_IMAGE_ID";

#[tokio::test]
#[ignore = "requires live Modal credentials"]
async fn dict_roundtrip_live() -> Result<()> {
    let modalrs_bin = modalrs_bin()?;
    let dict_name = format!("modalrs-cli-dict-{}", Uuid::new_v4().simple());
    let key = "integration-key";

    let mut client = ModalClient::connect().await?;
    let environment = client
        .environment()
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| "main".to_string());

    let test_result = async {
        run_modalrs(
            &modalrs_bin,
            &["--color", "never", "dict", "create", dict_name.as_str()],
        )?;
        println!("created dict fixture: {dict_name}");

        let mut dict = client
            .dict()
            .from_name(&dict_name, &environment, Default::default())
            .await?;
        dict.put(key, &serde_json::json!({"status":"ok"})).await?;

        let get_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "dict",
                "get",
                dict_name.as_str(),
                key,
                "--json",
            ],
        )?;
        let get_value: Value = serde_json::from_str(get_output.trim())
            .context("failed to parse dict get output as JSON")?;
        assert_eq!(get_value, serde_json::json!({"status":"ok"}));

        let items_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "dict",
                "items",
                dict_name.as_str(),
                "--json",
            ],
        )?;
        let items: Value = serde_json::from_str(items_output.trim())
            .context("failed to parse dict items output as JSON")?;
        let entries = items
            .as_array()
            .ok_or_else(|| anyhow!("dict items output was not a JSON array"))?;
        assert!(
            entries
                .iter()
                .any(|item| item.get("key") == Some(&Value::String(key.to_string()))),
            "expected key '{}' in dict items output: {}",
            key,
            items_output
        );

        run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "dict",
                "clear",
                dict_name.as_str(),
                "--yes",
            ],
        )?;

        let mut dict = client
            .dict()
            .from_name(&dict_name, &environment, Default::default())
            .await?;
        assert_eq!(dict.len().await?, 0);

        Ok::<(), anyhow::Error>(())
    }
    .await;

    cleanup_dict(&mut client, &environment, &dict_name).await?;
    println!("cleaned dict fixture: {dict_name}");
    test_result
}

#[tokio::test]
#[ignore = "requires live Modal credentials"]
async fn billing_report_live_roundtrip() -> Result<()> {
    let modalrs_bin = modalrs_bin()?;
    let output = run_modalrs(
        &modalrs_bin,
        &["--color", "never", "billing", "report", "--json"],
    )?;
    let parsed: Value = serde_json::from_str(output.trim())
        .context("failed to parse billing report JSON output")?;
    assert!(
        parsed.is_array(),
        "billing report output should be a JSON array, got: {}",
        output
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires live Modal credentials and a runnable image fixture"]
async fn container_exec_live_roundtrip() -> Result<()> {
    let modalrs_bin = modalrs_bin()?;
    let image_id = test_image_id()?;
    let app_name = test_app_name().await?;
    let sandbox_name = format!("modalrs-cli-container-{}", Uuid::new_v4().simple());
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
        println!("created sandbox fixture: {created_id}");

        let exec_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "container",
                "exec",
                created_id.as_str(),
                "--",
                "/bin/echo",
                "modalrs-cli-container-live",
            ],
        )?;
        assert!(
            exec_output.contains("modalrs-cli-container-live"),
            "expected command output in container exec response, got: {:?}",
            exec_output
        );

        run_modalrs(
            &modalrs_bin,
            &["--color", "never", "container", "stop", created_id.as_str()],
        )?;
        Ok::<(), anyhow::Error>(())
    }
    .await;

    if let Some(sandbox_id) = sandbox_id.as_deref() {
        cleanup_sandbox(&modalrs_bin, sandbox_id).await?;
        println!("cleaned sandbox fixture: {sandbox_id}");
    }
    test_result
}

fn modalrs_bin() -> Result<PathBuf> {
    Ok(PathBuf::from(env!("CARGO_BIN_EXE_modalrs")))
}

async fn test_app_name() -> Result<String> {
    if let Ok(name) = env::var(TEST_APP_ENV) {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
    }

    let mut client = ModalClient::connect().await?;
    let environment = client
        .environment()
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| "main".to_string());
    let apps = client
        .apps()
        .list(&environment, AppListOptions::default())
        .await?;
    apps.into_iter()
        .find(|app| !app.name.trim().is_empty())
        .map(|app| app.name)
        .ok_or_else(|| anyhow!("no existing app found in environment '{}'", environment))
}

fn test_image_id() -> Result<String> {
    if let Ok(image_id) = env::var(TEST_IMAGE_ID_ENV) {
        let trimmed = image_id.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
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

async fn cleanup_dict(client: &mut ModalClient, environment: &str, dict_name: &str) -> Result<()> {
    client
        .dict()
        .delete(
            dict_name,
            environment,
            modal_rs::DictDeleteOptions::allow_missing(),
        )
        .await
        .with_context(|| format!("failed to cleanup dict {}", dict_name))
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

fn command_string(modalrs_bin: &PathBuf, args: &[&str]) -> String {
    format!("{} {}", modalrs_bin.display(), args.join(" "))
}
