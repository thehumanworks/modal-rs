use std::env;
use std::path::PathBuf;
use std::process::Command;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use modal_rs::ModalClient;
use modal_rs::agent_images::{AgentImageKind, get_agent_image_id};
use uuid::Uuid;

const TEST_IMAGE_ID_ENV: &str = "MODALRS_CLI_AGENT_CODEX_TEST_IMAGE_ID";
const TEST_APP_NAME: &str = "modalrs-agent-live";
const SANDBOX_AGENT_TAG: &str = "modalrs-agent-kind";

#[tokio::test]
#[ignore = "requires live Modal credentials and a stored Codex image id"]
async fn sandbox_up_and_terminate_with_codex_agent_live() -> Result<()> {
    let modalrs_bin = modalrs_bin()?;
    let image_id = test_image_id().await?;
    let sandbox_name = format!("modalrs-agent-codex-live-{}", Uuid::new_v4().simple());

    let mut sandbox_id = None;
    let test_result = async {
        let up_output = sandbox_up_output(&modalrs_bin, &image_id, Some(&sandbox_name))?;
        let created_sandbox_id = parse_prefixed_id(&up_output, "sb-")?;
        sandbox_id = Some(created_sandbox_id.clone());
        assert_codex_agent_tag(&created_sandbox_id).await?;

        let terminate_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "sandbox",
                "terminate",
                created_sandbox_id.as_str(),
            ],
        )?;
        assert!(
            terminate_output.contains(&created_sandbox_id),
            "expected terminated sandbox in output, got {:?}",
            terminate_output
        );

        assert_sandbox_missing(&created_sandbox_id).await?;
        sandbox_id = None;
        Ok::<(), anyhow::Error>(())
    }
    .await;

    if let Some(sandbox_id) = sandbox_id.as_deref() {
        cleanup_codex_resources(&modalrs_bin, sandbox_id).await?;
    }

    test_result
}

#[tokio::test]
#[ignore = "requires live Modal credentials, a stored Codex image id, and local Codex auth at $CODEX_HOME/auth.json or ~/.codex/auth.json"]
async fn agent_codex_exec_and_stream_live() -> Result<()> {
    let modalrs_bin = modalrs_bin()?;
    let image_id = test_image_id().await?;
    let exec_token = format!("modalrs-agent-exec-{}", Uuid::new_v4().simple());
    let stream_token = format!("modalrs-agent-stream-{}", Uuid::new_v4().simple());

    let mut sandbox_id = None;
    let test_result = async {
        let up_output = sandbox_up_output(&modalrs_bin, &image_id, None)?;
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
        cleanup_codex_resources(&modalrs_bin, sandbox_id).await?;
    }

    test_result
}

#[tokio::test]
#[ignore = "requires live Modal credentials, a stored Codex image id, and local Codex auth at $CODEX_HOME/auth.json or ~/.codex/auth.json"]
async fn agent_codex_spawn_and_poll_live() -> Result<()> {
    let modalrs_bin = modalrs_bin()?;
    let image_id = test_image_id().await?;
    let task_token = format!("modalrs-agent-spawn-{}", Uuid::new_v4().simple());

    let mut sandbox_id = None;
    let test_result = async {
        let up_output = sandbox_up_output(&modalrs_bin, &image_id, None)?;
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
                &["--color", "never", "sandbox", "poll", task_id.as_str()],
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
            completed_output.contains("\"is_error\": false"),
            "expected non-error completion, got {:?}",
            completed_output
        );

        Ok::<(), anyhow::Error>(())
    }
    .await;

    if let Some(sandbox_id) = sandbox_id.as_deref() {
        cleanup_codex_resources(&modalrs_bin, sandbox_id).await?;
    }

    test_result
}

fn modalrs_bin() -> Result<PathBuf> {
    Ok(PathBuf::from(env!("CARGO_BIN_EXE_modalrs")))
}

fn sandbox_up_output(modalrs_bin: &PathBuf, image_id: &str, name: Option<&str>) -> Result<String> {
    let mut args = vec![
        "--color",
        "never",
        "sandbox",
        "up",
        "--app",
        TEST_APP_NAME,
        "--image-id",
        image_id,
        "--agent",
        "codex",
    ];
    if let Some(name) = name {
        args.push("--name");
        args.push(name);
    }
    run_modalrs(modalrs_bin, &args)
}

async fn assert_codex_agent_tag(sandbox_id: &str) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let sandbox = client.sandbox().from_id(sandbox_id).await?;
    let tags = sandbox.get_tags(&mut client).await?;
    assert!(
        tags.iter()
            .any(|tag| tag.name == SANDBOX_AGENT_TAG && tag.value == "codex"),
        "expected `{SANDBOX_AGENT_TAG}=codex` tag, got {:?}",
        tags
    );
    Ok(())
}

async fn test_image_id() -> Result<String> {
    if let Ok(image_id) = env::var(TEST_IMAGE_ID_ENV) {
        let image_id = image_id.trim().to_string();
        if image_id.is_empty() {
            bail!("{TEST_IMAGE_ID_ENV} cannot be empty");
        }
        return Ok(image_id);
    }

    let mut client = ModalClient::connect().await?;
    let environment = client
        .environment()
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| "main".to_string());
    get_agent_image_id(&mut client, &environment, AgentImageKind::Codex)
        .await?
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| anyhow!("no stored Codex image id found for environment `{environment}`"))
}

async fn cleanup_codex_resources(modalrs_bin: &PathBuf, sandbox_id: &str) -> Result<()> {
    let terminate_result = run_modalrs(
        modalrs_bin,
        &["--color", "never", "sandbox", "terminate", sandbox_id],
    );
    if terminate_result.is_ok() {
        return Ok(());
    }

    let mut client = ModalClient::connect().await?;
    if let Ok(sandbox) = client.sandbox().from_id(sandbox_id).await {
        let _ = sandbox.terminate(&mut client).await;
    }
    Ok(())
}

async fn assert_sandbox_missing(sandbox_id: &str) -> Result<()> {
    for _ in 0..10 {
        let mut client = ModalClient::connect().await?;
        if client.sandbox().from_id(sandbox_id).await.is_err() {
            return Ok(());
        }
        thread::sleep(Duration::from_secs(2));
    }
    bail!("sandbox {sandbox_id} still exists after cleanup")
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
