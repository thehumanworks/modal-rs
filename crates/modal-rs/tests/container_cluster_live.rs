use std::env;
use std::error::Error;
use std::io;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use modal_rs::app::AppListOptions;
use modal_rs::{
    AppOptions, ClusterListOptions, ContainerExecFileDescriptor, ContainerExecOptions,
    ContainerExecOutputOptions, ContainerListOptions, Image, ModalClient, SandboxOptions,
};
use serde_json::Value;

const TEST_APP_ENV: &str = "MODAL_RS_CONTAINER_TEST_APP";
const TEST_IMAGE_ID_ENV: &str = "MODAL_RS_CONTAINER_TEST_IMAGE_ID";
const TEST_ENVIRONMENT_ENV: &str = "MODAL_RS_CONTAINER_TEST_ENVIRONMENT";

#[tokio::test]
#[ignore = "requires live Modal credentials, agpy image discovery, and at least one existing app fixture"]
async fn container_exec_live_roundtrip() -> Result<(), Box<dyn Error>> {
    let mut client = ModalClient::connect().await?;
    let environment = test_environment(&client)?;
    let app_name = discover_app_name(&mut client, &environment).await?;
    let image_id = discover_image_id()?;
    let image = Image::from_id(image_id);
    let app = client
        .get_or_create_app(&app_name, &environment, AppOptions::create_if_missing())
        .await?;

    let mut sandbox_id: Option<String> = None;
    let test_result = async {
        let sandbox_name = unique_name("modalrs-container-exec");
        let sandbox = client
            .sandboxes()
            .create(
                &app,
                &image,
                SandboxOptions::default()
                    .with_name(sandbox_name)
                    .with_entrypoint(vec!["sleep".to_string(), "infinity".to_string()]),
            )
            .await?;
        sandbox_id = Some(sandbox.id().to_string());

        let mut containers = client.containers();
        let listed = containers
            .list(ContainerListOptions::default().with_environment(environment.clone()))
            .await?;
        assert!(
            listed
                .iter()
                .all(|container| container.task_id.starts_with("ta-")),
            "expected task list entries to be ta-* IDs"
        );

        let session = containers
            .exec(
                sandbox.id(),
                ContainerExecOptions::default().with_command([
                    "/bin/sh",
                    "-lc",
                    "echo modal-rs-container-live",
                ]),
            )
            .await?;

        let mut output = containers
            .output(
                &session,
                ContainerExecOutputOptions::default().with_timeout_secs(30.0),
            )
            .await?;

        let mut stdout = Vec::new();
        for _ in 0..12 {
            let Some(chunk) = output.next_chunk().await? else {
                break;
            };
            for item in chunk.items {
                if matches!(
                    item.file_descriptor,
                    ContainerExecFileDescriptor::Stdout | ContainerExecFileDescriptor::Unspecified
                ) {
                    stdout.extend_from_slice(&item.data);
                }
            }
            if chunk.exit_code.is_some() {
                break;
            }
        }

        let wait = containers.wait(&session, 30.0).await?;
        assert!(wait.completed, "container exec did not complete");
        assert_eq!(wait.exit_code, Some(0), "container exec exit code mismatch");

        let stdout_text = String::from_utf8_lossy(&stdout);
        assert!(
            stdout_text.contains("modal-rs-container-live"),
            "expected marker string in stdout, got {:?}",
            stdout_text
        );

        Ok::<(), Box<dyn Error>>(())
    }
    .await;

    if let Some(sandbox_id) = sandbox_id.as_deref() {
        let cleanup_result = cleanup_sandbox(&mut client, sandbox_id).await;
        if test_result.is_ok() {
            cleanup_result?;
        }
    }

    test_result
}

#[tokio::test]
#[ignore = "requires live Modal credentials, agpy image discovery, and at least one existing app fixture"]
async fn container_stop_live_roundtrip() -> Result<(), Box<dyn Error>> {
    let mut client = ModalClient::connect().await?;
    let environment = test_environment(&client)?;
    let app_name = discover_app_name(&mut client, &environment).await?;
    let image_id = discover_image_id()?;
    let image = Image::from_id(image_id);
    let app = client
        .get_or_create_app(&app_name, &environment, AppOptions::create_if_missing())
        .await?;

    let mut sandbox_id: Option<String> = None;
    let test_result = async {
        let sandbox_name = unique_name("modalrs-container-stop");
        let sandbox = client
            .sandboxes()
            .create(
                &app,
                &image,
                SandboxOptions::default()
                    .with_name(sandbox_name)
                    .with_entrypoint(vec!["sleep".to_string(), "infinity".to_string()]),
            )
            .await?;
        sandbox_id = Some(sandbox.id().to_string());

        {
            let mut containers = client.containers();
            containers.stop(sandbox.id()).await?;
        }

        let wait_result = client.sandboxes().wait(&sandbox, Some(45.0)).await?;
        assert!(
            !wait_result.status.trim().is_empty(),
            "sandbox wait status should not be empty after container stop"
        );

        Ok::<(), Box<dyn Error>>(())
    }
    .await;

    if let Some(sandbox_id) = sandbox_id.as_deref() {
        let cleanup_result = cleanup_sandbox(&mut client, sandbox_id).await;
        if test_result.is_ok() {
            cleanup_result?;
        }
    }

    test_result
}

#[tokio::test]
#[ignore = "requires live Modal credentials; cluster fixture is optional and test passes list-only when absent"]
async fn cluster_list_get_live_roundtrip() -> Result<(), Box<dyn Error>> {
    let mut client = ModalClient::connect().await?;
    let environment = test_environment(&client)?;

    let mut clusters = client.clusters();
    let listed = clusters
        .list(ClusterListOptions::default().with_environment(environment))
        .await?;

    if listed.is_empty() {
        return Ok(());
    }

    let first = &listed[0];
    let fetched = clusters.get(&first.id).await?;
    assert_eq!(fetched.id, first.id);
    assert_eq!(fetched.app_id, first.app_id);

    Ok(())
}

fn test_environment(client: &ModalClient) -> Result<String, Box<dyn Error>> {
    if let Ok(environment) = env::var(TEST_ENVIRONMENT_ENV) {
        let trimmed = environment.trim();
        if trimmed.is_empty() {
            return Err(boxed_error(format!(
                "{TEST_ENVIRONMENT_ENV} cannot be empty when set"
            )));
        }
        return Ok(trimmed.to_string());
    }

    Ok(client.environment().unwrap_or("main").to_string())
}

async fn discover_app_name(
    client: &mut ModalClient,
    environment: &str,
) -> Result<String, Box<dyn Error>> {
    if let Ok(app_name) = env::var(TEST_APP_ENV) {
        let trimmed = app_name.trim();
        if trimmed.is_empty() {
            return Err(boxed_error(format!(
                "{TEST_APP_ENV} cannot be empty when set"
            )));
        }
        return Ok(trimmed.to_string());
    }

    let apps = client
        .apps()
        .list(environment, AppListOptions::default())
        .await?;
    if let Some(app_name) = apps
        .into_iter()
        .map(|app| app.name.trim().to_string())
        .find(|name| !name.is_empty())
    {
        return Ok(app_name);
    }

    Err(boxed_error(format!(
        "no existing app found in environment '{environment}'; set {TEST_APP_ENV} to an existing app name"
    )))
}

fn discover_image_id() -> Result<String, Box<dyn Error>> {
    if let Ok(image_id) = env::var(TEST_IMAGE_ID_ENV) {
        let trimmed = image_id.trim();
        if trimmed.is_empty() {
            return Err(boxed_error(format!(
                "{TEST_IMAGE_ID_ENV} cannot be empty when set"
            )));
        }
        return Ok(trimmed.to_string());
    }

    let output = Command::new("agpy")
        .args(["i", "id", "--codex"])
        .output()
        .map_err(|err| boxed_error(format!("failed to run `agpy i id --codex`: {err}")))?;
    if !output.status.success() {
        return Err(boxed_error(format!(
            "`agpy i id --codex` failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }

    let payload: Value = serde_json::from_slice(&output.stdout)
        .map_err(|err| boxed_error(format!("failed to parse JSON from agpy output: {err}")))?;
    let image_id = payload
        .get("image_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| boxed_error("agpy output did not include a non-empty image_id"))?;
    Ok(image_id.to_string())
}

async fn cleanup_sandbox(client: &mut ModalClient, sandbox_id: &str) -> Result<(), Box<dyn Error>> {
    match client.sandboxes().from_id(sandbox_id).await {
        Ok(sandbox) => {
            if let Err(err) = client.sandboxes().terminate(&sandbox).await {
                if !is_not_found(&err) {
                    return Err(Box::new(err));
                }
            }
        }
        Err(err) => {
            if !is_not_found(&err) {
                return Err(Box::new(err));
            }
        }
    }

    Ok(())
}

fn is_not_found(err: &modal_rs::Error) -> bool {
    matches!(err, modal_rs::Error::Status(status) if status.code() == tonic::Code::NotFound)
}

fn unique_name(prefix: &str) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{prefix}-{now}-{}", std::process::id())
}

fn boxed_error(message: impl Into<String>) -> Box<dyn Error> {
    Box::new(io::Error::other(message.into()))
}
