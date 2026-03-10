use std::env;
use std::path::PathBuf;
use std::process::Command;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use modal_rs::{
    ModalClient, SandboxExecExitStatus, SandboxExecOptions, SandboxListOptions,
    VolumeDeleteOptions, VolumeFromNameOptions,
};
use serde_json::Value;
use uuid::Uuid;

const TEST_IMAGE_ID_ENV: &str = "MODALRS_CLI_AGENT_CODEX_TEST_IMAGE_ID";

#[tokio::test]
#[ignore = "requires live Modal credentials, agpy, and local Codex auth at $CODEX_HOME/auth.json or ~/.codex/auth.json"]
async fn agent_codex_up_and_down_live() -> Result<()> {
    let modalrs_bin = modalrs_bin()?;
    let image_id = test_image_id()?;
    let volume_name = format!("modalrs-agent-codex-live-{}", Uuid::new_v4().simple());

    let mut sandbox_id = None;
    let test_result = async {
        let up_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "agent",
                "codex",
                "up",
                "--image-id",
                image_id.as_str(),
                "--repo",
                "thehumanworks/modal-rs",
                "--with-volume",
                volume_name.as_str(),
            ],
        )?;
        let created_sandbox_id = parse_prefixed_id(&up_output, "sb-")?;
        sandbox_id = Some(created_sandbox_id.clone());
        assert!(
            up_output.contains("workdir /modal-rs"),
            "expected derived repo workdir, got {:?}",
            up_output
        );
        assert!(
            up_output.contains(&format!("volume {volume_name}")),
            "expected managed volume line, got {:?}",
            up_output
        );
        let auth_json = read_sandbox_codex_auth(&created_sandbox_id).await?;
        assert!(
            auth_json.get("tokens").is_some(),
            "expected tokens in sandbox auth payload, got {:?}",
            auth_json
        );
        assert_repo_checkout_ready(&created_sandbox_id, "/modal-rs", "thehumanworks/modal-rs")
            .await?;

        let down_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "agent",
                "codex",
                "down",
                "--sandbox-id",
                created_sandbox_id.as_str(),
                "--cleanup-volume",
            ],
        )?;
        assert!(
            down_output.contains(&created_sandbox_id),
            "expected terminated sandbox in output, got {:?}",
            down_output
        );
        assert!(
            down_output.contains(&volume_name),
            "expected deleted volume in output, got {:?}",
            down_output
        );

        assert_sandbox_missing(&created_sandbox_id).await?;
        assert_volume_missing(&volume_name).await?;
        sandbox_id = None;
        Ok::<(), anyhow::Error>(())
    }
    .await;

    if let Some(sandbox_id) = sandbox_id.as_deref() {
        cleanup_codex_resources(&modalrs_bin, sandbox_id, Some(&volume_name)).await?;
    }

    test_result
}

#[tokio::test]
#[ignore = "requires live Modal credentials, agpy, and local Codex auth at $CODEX_HOME/auth.json or ~/.codex/auth.json"]
async fn agent_codex_exec_and_stream_live() -> Result<()> {
    let modalrs_bin = modalrs_bin()?;
    let image_id = test_image_id()?;
    let exec_token = format!("modalrs-agent-exec-{}", Uuid::new_v4().simple());
    let stream_token = format!("modalrs-agent-stream-{}", Uuid::new_v4().simple());

    let mut sandbox_id = None;
    let test_result = async {
        let up_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "agent",
                "codex",
                "up",
                "--image-id",
                image_id.as_str(),
            ],
        )?;
        let created_sandbox_id = parse_prefixed_id(&up_output, "sb-")?;
        sandbox_id = Some(created_sandbox_id.clone());

        let exec_prompt = format!("Reply with exactly {exec_token} and nothing else.");
        let exec_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "agent",
                "codex",
                "exec",
                "--sandbox-id",
                created_sandbox_id.as_str(),
                exec_prompt.as_str(),
            ],
        )?;
        assert!(
            exec_output.contains(&exec_token),
            "expected exec token in output, got {:?}",
            exec_output
        );

        let stream_prompt = format!("Reply with exactly {stream_token} and nothing else.");
        let stream_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "agent",
                "codex",
                "stream",
                "--sandbox-id",
                created_sandbox_id.as_str(),
                stream_prompt.as_str(),
            ],
        )?;
        assert!(
            stream_output.contains(&stream_token),
            "expected stream token in output, got {:?}",
            stream_output
        );

        Ok::<(), anyhow::Error>(())
    }
    .await;

    if let Some(sandbox_id) = sandbox_id.as_deref() {
        cleanup_codex_resources(&modalrs_bin, sandbox_id, None).await?;
    }

    test_result
}

#[tokio::test]
#[ignore = "requires live Modal credentials, agpy, and local Codex auth at $CODEX_HOME/auth.json or ~/.codex/auth.json"]
async fn agent_codex_spawn_and_poll_live() -> Result<()> {
    let modalrs_bin = modalrs_bin()?;
    let image_id = test_image_id()?;
    let task_token = format!("modalrs-agent-spawn-{}", Uuid::new_v4().simple());

    let mut sandbox_id = None;
    let test_result = async {
        let up_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "agent",
                "codex",
                "up",
                "--image-id",
                image_id.as_str(),
            ],
        )?;
        let created_sandbox_id = parse_prefixed_id(&up_output, "sb-")?;
        sandbox_id = Some(created_sandbox_id.clone());

        let prompt = format!("Reply with exactly {task_token} and nothing else.");
        let spawn_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "agent",
                "codex",
                "spawn",
                "--sandbox-id",
                created_sandbox_id.as_str(),
                prompt.as_str(),
            ],
        )?;
        let task_id = parse_prefixed_id(&spawn_output, "fc-")?;

        let mut saw_pending = false;
        let mut completed_output = None;
        for _ in 0..20 {
            let poll_output = run_modalrs(
                &modalrs_bin,
                &[
                    "--color",
                    "never",
                    "agent",
                    "codex",
                    "poll",
                    task_id.as_str(),
                ],
            )?;
            if poll_output.contains("status pending") {
                saw_pending = true;
                thread::sleep(Duration::from_secs(3));
                continue;
            }
            if poll_output.contains("status completed") {
                completed_output = Some(poll_output);
                break;
            }
            if poll_output.contains("status expired") {
                bail!("task {task_id} expired before completion");
            }
            bail!("unexpected poll output for {task_id}: {poll_output:?}");
        }

        let completed_output = completed_output
            .ok_or_else(|| anyhow!("task {task_id} never reached completed state"))?;
        assert!(
            saw_pending || completed_output.contains("status completed"),
            "expected pending or completed state transition, got {:?}",
            completed_output
        );
        assert!(
            completed_output.contains(&task_token),
            "expected task token in completed output, got {:?}",
            completed_output
        );
        assert!(
            completed_output.contains("is_error false"),
            "expected non-error completion, got {:?}",
            completed_output
        );

        Ok::<(), anyhow::Error>(())
    }
    .await;

    if let Some(sandbox_id) = sandbox_id.as_deref() {
        cleanup_codex_resources(&modalrs_bin, sandbox_id, None).await?;
    }

    test_result
}

fn modalrs_bin() -> Result<PathBuf> {
    Ok(PathBuf::from(env!("CARGO_BIN_EXE_modalrs")))
}

async fn read_sandbox_codex_auth(sandbox_id: &str) -> Result<Value> {
    let mut client = ModalClient::connect().await?;
    let sandbox = client.sandbox().from_id(sandbox_id).await?;
    let mut filesystem = sandbox.filesystem(&mut client).await?;
    let bytes = filesystem.read_file("/root/.codex/auth.json").await?;
    serde_json::from_slice(&bytes).context("failed to parse sandbox Codex auth.json")
}

async fn assert_repo_checkout_ready(
    sandbox_id: &str,
    workdir: &str,
    expected_repo: &str,
) -> Result<()> {
    let expected_remote = format!("https://github.com/{expected_repo}.git");
    for _ in 0..20 {
        let mut client = ModalClient::connect().await?;
        let sandbox = client.sandbox().from_id(sandbox_id).await?;
        let result = client
            .sandbox()
            .exec(
                &sandbox,
                SandboxExecOptions::new(vec![
                    "git",
                    "-C",
                    workdir,
                    "config",
                    "--get",
                    "remote.origin.url",
                ]),
            )
            .await?;
        if matches!(result.exit_status, SandboxExecExitStatus::Code(0)) {
            let stdout = result.stdout.unwrap_or_default();
            if String::from_utf8_lossy(&stdout).trim() == expected_remote {
                return Ok(());
            }
        }
        thread::sleep(Duration::from_secs(2));
    }

    bail!(
        "repository checkout for {expected_repo} was not ready in sandbox {sandbox_id} at {workdir}"
    )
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

async fn cleanup_codex_resources(
    modalrs_bin: &PathBuf,
    sandbox_id: &str,
    volume_name: Option<&str>,
) -> Result<()> {
    let down_result = run_modalrs(
        modalrs_bin,
        &[
            "--color",
            "never",
            "agent",
            "codex",
            "down",
            "--sandbox-id",
            sandbox_id,
            "--cleanup-volume",
        ],
    );
    if down_result.is_ok() {
        return Ok(());
    }

    let mut client = ModalClient::connect().await?;
    if let Ok(sandbox) = client.sandbox().from_id(sandbox_id).await {
        let _ = sandbox.terminate(&mut client).await;
    }
    if let Some(volume_name) = volume_name {
        let environment = client
            .environment()
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| "main".to_string());
        client
            .volume()
            .delete(
                volume_name,
                &environment,
                VolumeDeleteOptions::allow_missing(),
            )
            .await?;
    }
    Ok(())
}

async fn assert_sandbox_missing(sandbox_id: &str) -> Result<()> {
    for _ in 0..10 {
        let mut client = ModalClient::connect().await?;
        let environment = client
            .environment()
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| "main".to_string());
        let sandboxes = client
            .sandbox()
            .list(SandboxListOptions {
                app_id: None,
                environment_name: Some(environment),
                include_finished: false,
                before_timestamp: None,
                tags: Vec::new(),
            })
            .await?;
        if sandboxes.iter().all(|sandbox| sandbox.id != sandbox_id) {
            return Ok(());
        }
        thread::sleep(Duration::from_secs(2));
    }
    bail!("sandbox {sandbox_id} still exists after cleanup")
}

async fn assert_volume_missing(volume_name: &str) -> Result<()> {
    for _ in 0..10 {
        let mut client = ModalClient::connect().await?;
        let environment = client
            .environment()
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| "main".to_string());
        match client
            .volume()
            .from_name(volume_name, &environment, VolumeFromNameOptions::default())
            .await
        {
            Ok(_) => {
                thread::sleep(Duration::from_secs(2));
                continue;
            }
            Err(err) if err.to_string().to_ascii_lowercase().contains("not found") => {
                return Ok(());
            }
            Err(err) => return Err(err.into()),
        }
    }
    bail!("volume {volume_name} still exists after cleanup")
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

fn parse_prefixed_id(stdout: &str, prefix: &str) -> Result<String> {
    stdout
        .split_whitespace()
        .find(|token| token.starts_with(prefix))
        .map(ToOwned::to_owned)
        .ok_or_else(|| anyhow!("could not parse {prefix} id from output: {stdout:?}"))
}

fn command_string(modalrs_bin: &PathBuf, args: &[&str]) -> String {
    format!("{} {}", modalrs_bin.display(), args.join(" "))
}
