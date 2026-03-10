use std::collections::HashMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use modal_rs::agent_images::{self, AgentImageKind};
use modal_rs::function::FunctionFromNameOptions;
use modal_rs::{
    AppOptions, FunctionCall, Image, ModalClient, Sandbox, SandboxExecExitStatus,
    SandboxExecOptions, SandboxInfo, SandboxListOptions, SandboxOptions, SandboxTag, Secret,
    SecretFromNameOptions, Volume, VolumeCreateOptions, VolumeDeleteOptions, VolumeFromNameOptions,
    VolumeFsVersion,
};
use serde::{Deserialize, Serialize};
use tokio::fs as tokio_fs;

use crate::ops::shell;

const DEFAULT_AGENT_APP_NAME: &str = "modalrs-agent";
const DEFAULT_REASONING_EFFORT: &str = "xhigh";
const DEFAULT_CODEX_MODEL: &str = "gpt-5.3-codex";
const DEFAULT_WORKDIR: &str = agent_images::DEFAULT_WORKDIR;
const AGPY_REMOTE_APP_NAME: &str = "agpy-remote";
const INIT_REPO_FROM_GITHUB_FUNCTION: &str = "init_repo_from_github";
const CODEX_EXEC_FUNCTION: &str = "codex_exec";
const DEFAULT_REPO_BRANCH: &str = "main";
const DEFAULT_CODEX_EXEC_TIMEOUT_SECS: u32 = 7_200;
const DEFAULT_EXEC_ENV: &[(&str, &str)] = &[("HOME", "/root"), ("IS_SANDBOX", "1")];
const SANDBOX_CODEX_HOME: &str = "/root/.codex";
const SANDBOX_CODEX_AUTH_PATH: &str = "/root/.codex/auth.json";

const TAG_AGENT_KIND: &str = "modalrs-agent-kind";
const TAG_WORKDIR: &str = "modalrs-agent-workdir";
const TAG_VOLUME_NAME: &str = "modalrs-agent-volume-name";
const TAG_VOLUME_MANAGED: &str = "modalrs-agent-volume-managed";
const TAG_REPO: &str = "modalrs-agent-repo";
const TAG_PTY: &str = "modalrs-agent-pty";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCodexUpInput {
    pub volume_name: Option<String>,
    pub workdir: Option<String>,
    pub repo: Option<String>,
    pub branch: Option<String>,
    pub timeout_secs: Option<u32>,
    pub idle_timeout_secs: Option<u32>,
    pub secret_names: Vec<String>,
    pub env: HashMap<String, String>,
    pub pty: bool,
    pub image_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCodexDownInput {
    pub sandbox_ids: Vec<String>,
    pub cleanup_volume: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCodexTaskInput {
    pub sandbox_id: String,
    pub prompt: String,
    pub model: Option<String>,
    pub reasoning_effort: Option<String>,
    pub developer_instructions: Option<String>,
    pub env: HashMap<String, String>,
    pub secret_names: Vec<String>,
    pub timeout_secs: Option<u32>,
    pub workdir: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCodexSpawnInput {
    pub sandbox_id: String,
    pub prompt: String,
    pub model: Option<String>,
    pub reasoning_effort: Option<String>,
    pub developer_instructions: Option<String>,
    pub env: HashMap<String, String>,
    pub secret_names: Vec<String>,
    pub timeout_secs: Option<u32>,
    pub workdir: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCodexPollInput {
    pub task_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCodexUpResult {
    pub sandbox_id: String,
    pub workdir: String,
    pub image_id: String,
    pub volume_name: Option<String>,
    pub volume_managed: bool,
    pub repo: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCodexDownResult {
    pub terminated_sandbox_ids: Vec<String>,
    pub deleted_volume_names: Vec<String>,
    pub skipped_cleanup_messages: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCodexSpawnResult {
    pub sandbox_id: String,
    pub task_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentCodexPollStatus {
    Pending,
    Completed,
    Expired,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCodexPollResult {
    pub task_id: String,
    pub status: AgentCodexPollStatus,
    pub result: Option<RemoteCodexExecResult>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteCodexExecResult {
    pub content: String,
    pub is_error: bool,
}

#[derive(Debug, Clone)]
struct ManagedVolume {
    volume: Volume,
    name: String,
    managed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct InitRepoFromGithubResult {
    status: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LocalCodexAuth {
    source_path: PathBuf,
    contents: Vec<u8>,
}

pub async fn codex_up(
    client: &mut ModalClient,
    environment: &str,
    input: AgentCodexUpInput,
) -> Result<AgentCodexUpResult> {
    let repo = normalize_optional_value(input.repo.as_deref()).map(ToOwned::to_owned);
    let mut secret_names = normalize_values(&input.secret_names);
    if repo.is_some() && !secret_names.iter().any(|name| name == "github") {
        secret_names.push("github".to_string());
    }
    let branch = normalize_optional_value(input.branch.as_deref())
        .unwrap_or(DEFAULT_REPO_BRANCH)
        .to_string();
    let workdir = resolve_up_workdir(repo.as_deref(), input.workdir.as_deref())?;
    let image_id =
        resolve_requested_codex_image_id(client, environment, input.image_id.as_deref()).await?;
    let app = client
        .app()
        .from_name(
            DEFAULT_AGENT_APP_NAME,
            environment,
            AppOptions::create_if_missing(),
        )
        .await?;
    let image = Image::from_id(image_id.clone());
    let secrets = resolve_secrets(client, environment, &secret_names).await?;
    let managed_volume =
        if let Some(volume_name) = normalize_optional_value(input.volume_name.as_deref()) {
            Some(ensure_volume(client, environment, volume_name).await?)
        } else {
            None
        };

    let mut options = SandboxOptions::default()
        .with_ssh_port()
        .with_workdir(workdir.clone());
    if let Some(timeout_secs) = input.timeout_secs {
        options = options.with_timeout(timeout_secs);
    }
    if let Some(idle_timeout_secs) = input.idle_timeout_secs {
        options = options.with_idle_timeout(idle_timeout_secs);
    }
    if !input.env.is_empty() {
        options = options.with_env(input.env);
    }
    if !secrets.is_empty() {
        options = options.with_secrets(secrets);
    }
    if let Some(volume) = managed_volume.as_ref() {
        options = options.with_volume(&volume.volume, workdir.clone());
    }

    let sandbox = client
        .sandbox()
        .create(&app, &image, options)
        .await
        .with_context(|| {
            format!("failed to create managed Codex sandbox in app `{DEFAULT_AGENT_APP_NAME}`")
        })?;

    if let Err(err) = sync_local_codex_auth_for_sandbox(client, &sandbox).await {
        let _ = sandbox.terminate(client).await;
        return Err(err).context(format!(
            "failed to install local Codex auth into sandbox `{}`",
            sandbox.id()
        ));
    }

    write_managed_codex_tags(
        client,
        &sandbox,
        &workdir,
        managed_volume.as_ref(),
        repo.as_deref(),
        input.pty,
    )
    .await?;

    if let Some(repo) = repo.as_deref()
        && let Err(err) =
            init_repo_from_github(client, environment, sandbox.id(), repo, &branch, &workdir).await
    {
        let _ = sandbox.terminate(client).await;
        return Err(err).context(format!(
            "repository bootstrap failed for sandbox `{}`",
            sandbox.id()
        ));
    }

    Ok(AgentCodexUpResult {
        sandbox_id: sandbox.id().to_string(),
        workdir,
        image_id,
        volume_name: managed_volume.as_ref().map(|item| item.name.clone()),
        volume_managed: managed_volume
            .as_ref()
            .map(|item| item.managed)
            .unwrap_or(false),
        repo,
    })
}

pub async fn codex_down(
    client: &mut ModalClient,
    environment: &str,
    input: AgentCodexDownInput,
) -> Result<AgentCodexDownResult> {
    let live_sandboxes = list_live_codex_sandboxes(client, environment).await?;
    let requested_ids = normalize_values(&input.sandbox_ids);
    let no_requested_ids = requested_ids.is_empty();
    let target_ids = if requested_ids.is_empty() {
        live_sandboxes
            .iter()
            .map(|sandbox| sandbox.id.clone())
            .collect::<Vec<_>>()
    } else {
        requested_ids
    };

    let target_id_set = target_ids.to_vec();

    let mut terminated_sandbox_ids = Vec::new();
    let mut deleted_volume_names = Vec::new();
    let mut skipped_cleanup_messages = Vec::new();
    let mut pending_volume_deletes = Vec::<String>::new();

    for sandbox_id in target_ids {
        let sandbox = match client.sandbox().from_id(&sandbox_id).await {
            Ok(sandbox) => sandbox,
            Err(err) => {
                if is_not_found_error(&err) {
                    skipped_cleanup_messages.push(format!("skipped missing sandbox {sandbox_id}"));
                    continue;
                }
                return Err(err.into());
            }
        };

        let tags = sandbox
            .get_tags(client)
            .await
            .with_context(|| format!("failed to read tags for sandbox `{sandbox_id}`"))?;

        if input.cleanup_volume {
            match volume_cleanup_action(&sandbox_id, &tags, &live_sandboxes, &target_id_set) {
                VolumeCleanupAction::Delete(volume_name) => {
                    pending_volume_deletes.push(volume_name)
                }
                VolumeCleanupAction::Skip(message) => skipped_cleanup_messages.push(message),
            }
        }

        match sandbox.terminate(client).await {
            Ok(()) => terminated_sandbox_ids.push(sandbox_id),
            Err(err) if is_not_found_error(&err) => {
                skipped_cleanup_messages.push(format!("skipped missing sandbox {}", sandbox.id()));
            }
            Err(err) => return Err(err.into()),
        }
    }

    pending_volume_deletes.sort();
    pending_volume_deletes.dedup();
    for volume_name in pending_volume_deletes {
        client
            .volume()
            .delete(
                &volume_name,
                environment,
                VolumeDeleteOptions::allow_missing(),
            )
            .await
            .with_context(|| format!("failed to delete managed volume `{volume_name}`"))?;
        deleted_volume_names.push(volume_name);
    }

    if no_requested_ids && terminated_sandbox_ids.is_empty() && skipped_cleanup_messages.is_empty()
    {
        skipped_cleanup_messages.push("no running managed Codex sandboxes".to_string());
    }

    Ok(AgentCodexDownResult {
        terminated_sandbox_ids,
        deleted_volume_names,
        skipped_cleanup_messages,
    })
}

pub async fn codex_exec(
    client: &mut ModalClient,
    environment: &str,
    input: AgentCodexTaskInput,
) -> Result<()> {
    sync_local_codex_auth(client, &input.sandbox_id).await?;
    let workdir = resolve_task_workdir(client, &input.sandbox_id, input.workdir.as_deref()).await?;
    let secrets = resolve_secrets(client, environment, &input.secret_names).await?;
    let sandbox = client.sandbox().from_id(&input.sandbox_id).await?;
    let mut options = SandboxExecOptions::new(build_direct_codex_command(&input, false));
    options = options.with_workdir(workdir);
    if let Some(timeout_secs) = input.timeout_secs {
        options = options.with_timeout(timeout_secs);
    }
    if !secrets.is_empty() {
        options = options.with_secrets(secrets);
    }

    let result = client
        .sandbox()
        .exec(&sandbox, options)
        .await
        .with_context(|| format!("failed to run Codex exec in sandbox `{}`", input.sandbox_id))?;

    write_exec_output(result.stdout.as_deref(), false)?;
    write_exec_output(result.stderr.as_deref(), true)?;
    ensure_exec_success(result.exit_status)
}

pub async fn codex_stream(
    client: &mut ModalClient,
    environment: &str,
    input: AgentCodexTaskInput,
) -> Result<()> {
    sync_local_codex_auth(client, &input.sandbox_id).await?;
    let workdir = resolve_task_workdir(client, &input.sandbox_id, input.workdir.as_deref()).await?;
    let secrets = resolve_secrets(client, environment, &input.secret_names).await?;

    let mut options =
        SandboxExecOptions::new(build_direct_codex_command(&input, false)).with_workdir(workdir);
    if let Some(timeout_secs) = input.timeout_secs {
        options = options.with_timeout(timeout_secs);
    }
    if !secrets.is_empty() {
        options = options.with_secrets(secrets);
    }

    shell::run_exec_stream(client, &input.sandbox_id, options, true).await
}

pub async fn codex_spawn(
    client: &mut ModalClient,
    environment: &str,
    input: AgentCodexSpawnInput,
) -> Result<AgentCodexSpawnResult> {
    sync_local_codex_auth(client, &input.sandbox_id).await?;
    let workdir = resolve_task_workdir(client, &input.sandbox_id, input.workdir.as_deref()).await?;
    let function = client
        .function()
        .from_name(
            AGPY_REMOTE_APP_NAME,
            CODEX_EXEC_FUNCTION,
            FunctionFromNameOptions::default().with_environment_name(environment),
        )
        .await?;
    let call = function
        .spawn(
            client,
            (
                input.sandbox_id.clone(),
                input.prompt,
                normalize_optional_value(input.model.as_deref())
                    .unwrap_or(DEFAULT_CODEX_MODEL)
                    .to_string(),
                normalize_optional_value(input.reasoning_effort.as_deref())
                    .unwrap_or(DEFAULT_REASONING_EFFORT)
                    .to_string(),
                normalize_optional_value(input.developer_instructions.as_deref())
                    .map(ToOwned::to_owned),
                true,
                true,
                false,
                None::<String>,
                input
                    .timeout_secs
                    .unwrap_or(DEFAULT_CODEX_EXEC_TIMEOUT_SECS),
                workdir,
                encode_env_csv(&input.env),
                encode_csv(&normalize_values(&input.secret_names)),
            ),
        )
        .await?;
    Ok(AgentCodexSpawnResult {
        sandbox_id: input.sandbox_id,
        task_id: call.id().to_string(),
    })
}

pub async fn codex_poll(
    client: &mut ModalClient,
    input: AgentCodexPollInput,
) -> Result<AgentCodexPollResult> {
    let mut call = FunctionCall::from_id(client, &input.task_id).await?;
    match call.poll::<RemoteCodexExecResult>(client).await {
        Ok(Some(result)) => Ok(AgentCodexPollResult {
            task_id: input.task_id,
            status: AgentCodexPollStatus::Completed,
            result: Some(result),
        }),
        Ok(None) => Ok(AgentCodexPollResult {
            task_id: input.task_id,
            status: AgentCodexPollStatus::Pending,
            result: None,
        }),
        Err(err) if is_output_expired_error(&err) => Ok(AgentCodexPollResult {
            task_id: input.task_id,
            status: AgentCodexPollStatus::Expired,
            result: None,
        }),
        Err(err) => Err(err.into()),
    }
}

fn build_direct_codex_command(input: &AgentCodexTaskInput, output_json: bool) -> Vec<String> {
    let mut command = Vec::new();
    let env_assignments = build_direct_env_assignments(&input.env);
    if !env_assignments.is_empty() {
        command.push("env".to_string());
        command.extend(env_assignments);
    }
    command.extend([
        "codex".to_string(),
        "exec".to_string(),
        "--skip-git-repo-check".to_string(),
        "-c".to_string(),
        format!(
            "model_reasoning_effort={}",
            normalize_optional_value(input.reasoning_effort.as_deref())
                .unwrap_or(DEFAULT_REASONING_EFFORT)
                .to_ascii_lowercase()
        ),
        "--model".to_string(),
        normalize_optional_value(input.model.as_deref())
            .unwrap_or(DEFAULT_CODEX_MODEL)
            .to_ascii_lowercase(),
        "--dangerously-bypass-approvals-and-sandbox".to_string(),
    ]);
    if output_json {
        command.push("--json".to_string());
    }
    if let Some(instructions) = normalize_optional_value(input.developer_instructions.as_deref()) {
        command.push("-c".to_string());
        command.push(format!("developer_instructions='{instructions}'"));
    }
    command.push(input.prompt.clone());
    command
}

fn build_direct_env_assignments(env: &HashMap<String, String>) -> Vec<String> {
    let mut merged = DEFAULT_EXEC_ENV
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect::<HashMap<_, _>>();
    for (key, value) in env {
        merged.insert(key.clone(), value.clone());
    }

    let mut entries = merged.into_iter().collect::<Vec<_>>();
    entries.sort_by(|(left, _), (right, _)| left.cmp(right));
    entries
        .into_iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect()
}

fn encode_env_csv(env: &HashMap<String, String>) -> Option<String> {
    if env.is_empty() {
        return None;
    }
    let mut entries = env
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>();
    entries.sort();
    Some(entries.join(","))
}

fn encode_csv(values: &[String]) -> Option<String> {
    if values.is_empty() {
        None
    } else {
        Some(values.join(","))
    }
}

async fn sync_local_codex_auth(client: &mut ModalClient, sandbox_id: &str) -> Result<()> {
    let sandbox = client.sandbox().from_id(sandbox_id).await?;
    sync_local_codex_auth_for_sandbox(client, &sandbox).await
}

async fn sync_local_codex_auth_for_sandbox(
    client: &mut ModalClient,
    sandbox: &Sandbox,
) -> Result<()> {
    let auth = load_local_codex_auth().await?;
    let mut filesystem = sandbox
        .filesystem(client)
        .await
        .with_context(|| format!("failed to open filesystem for sandbox `{}`", sandbox.id()))?;
    filesystem
        .mkdir(SANDBOX_CODEX_HOME, true)
        .await
        .with_context(|| {
            format!(
                "failed to create Codex auth directory `{SANDBOX_CODEX_HOME}` in sandbox `{}`",
                sandbox.id()
            )
        })?;
    filesystem
        .write_file(SANDBOX_CODEX_AUTH_PATH, &auth.contents, true)
        .await
        .with_context(|| {
            format!(
                "failed to write Codex auth file from `{}` to sandbox `{}`",
                auth.source_path.display(),
                sandbox.id()
            )
        })?;
    Ok(())
}

async fn load_local_codex_auth() -> Result<LocalCodexAuth> {
    let source_path = resolve_local_codex_auth_path()?;
    let contents = tokio_fs::read(&source_path).await.with_context(|| {
        format!(
            "failed to read local Codex auth file `{}`",
            source_path.display()
        )
    })?;
    if contents.is_empty() {
        bail!("local Codex auth file `{}` is empty", source_path.display());
    }
    serde_json::from_slice::<serde_json::Value>(&contents).with_context(|| {
        format!(
            "local Codex auth file `{}` does not contain valid JSON",
            source_path.display()
        )
    })?;
    Ok(LocalCodexAuth {
        source_path,
        contents,
    })
}

fn resolve_local_codex_auth_path() -> Result<PathBuf> {
    let codex_home = std::env::var_os("CODEX_HOME").map(PathBuf::from);
    let home = dirs::home_dir();
    codex_auth_path_from_roots(codex_home.as_deref(), home.as_deref())
}

fn codex_auth_path_from_roots(codex_home: Option<&Path>, home: Option<&Path>) -> Result<PathBuf> {
    if let Some(codex_home) = codex_home.filter(|path| !path.as_os_str().is_empty()) {
        return Ok(codex_home.join("auth.json"));
    }

    let home = home.ok_or_else(|| {
        anyhow!("could not determine Codex auth path; set `CODEX_HOME` or `HOME`")
    })?;
    Ok(home.join(".codex").join("auth.json"))
}

async fn init_repo_from_github(
    client: &mut ModalClient,
    environment: &str,
    sandbox_id: &str,
    repo: &str,
    branch: &str,
    workdir: &str,
) -> Result<()> {
    let function = client
        .function()
        .from_name(
            AGPY_REMOTE_APP_NAME,
            INIT_REPO_FROM_GITHUB_FUNCTION,
            FunctionFromNameOptions::default().with_environment_name(environment),
        )
        .await?;
    let response: InitRepoFromGithubResult = function
        .remote(
            client,
            (
                sandbox_id.to_string(),
                repo.to_string(),
                branch.to_string(),
                workdir.to_string(),
                true,
                false,
                true,
            ),
        )
        .await?;
    if response.status != "ok" {
        bail!(
            "`{INIT_REPO_FROM_GITHUB_FUNCTION}` returned unexpected status `{}`",
            response.status
        );
    }
    Ok(())
}

async fn resolve_requested_codex_image_id(
    client: &mut ModalClient,
    environment: &str,
    explicit_image_id: Option<&str>,
) -> Result<String> {
    let explicit = normalize_optional_value(explicit_image_id).map(ToOwned::to_owned);
    let stored =
        agent_images::get_agent_image_id(client, environment, AgentImageKind::Codex).await?;
    resolve_codex_image_id_choice(explicit, stored)
}

fn resolve_codex_image_id_choice(
    explicit_image_id: Option<String>,
    stored_image_id: Option<String>,
) -> Result<String> {
    let candidate = explicit_image_id
        .or(stored_image_id)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            anyhow!(
                "no stored Codex image ID found; pass `--image-id im-...` or populate the cached Codex image ID first"
            )
        })?;
    if !candidate.starts_with("im-") {
        bail!("expected an image id like `im-...`, got `{candidate}`");
    }
    Ok(candidate)
}

async fn ensure_volume(
    client: &mut ModalClient,
    environment: &str,
    volume_name: &str,
) -> Result<ManagedVolume> {
    match client
        .volume()
        .from_name(volume_name, environment, VolumeFromNameOptions::default())
        .await
    {
        Ok(volume) => Ok(ManagedVolume {
            volume,
            name: volume_name.to_string(),
            managed: false,
        }),
        Err(err) if is_not_found_error(&err) => {
            let volume = client
                .volume()
                .create(
                    volume_name,
                    environment,
                    VolumeCreateOptions::default().with_version(VolumeFsVersion::V2),
                )
                .await?;
            Ok(ManagedVolume {
                volume,
                name: volume_name.to_string(),
                managed: true,
            })
        }
        Err(err) => Err(err.into()),
    }
}

async fn resolve_secrets(
    client: &mut ModalClient,
    environment: &str,
    secret_names: &[String],
) -> Result<Vec<Secret>> {
    let secret_names = normalize_values(secret_names);
    let mut secrets = Vec::with_capacity(secret_names.len());
    for secret_name in secret_names {
        let secret = client
            .secret()
            .from_name(&secret_name, environment, SecretFromNameOptions::default())
            .await?;
        secrets.push(secret);
    }
    Ok(secrets)
}

async fn resolve_task_workdir(
    client: &mut ModalClient,
    sandbox_id: &str,
    requested_workdir: Option<&str>,
) -> Result<String> {
    if let Some(workdir) = normalize_optional_value(requested_workdir) {
        return Ok(normalize_absolute_path(workdir));
    }

    let sandbox = client.sandbox().from_id(sandbox_id).await?;
    let tags = sandbox.get_tags(client).await?;
    Ok(tag_value(&tags, TAG_WORKDIR)
        .map(normalize_absolute_path)
        .unwrap_or_else(|| DEFAULT_WORKDIR.to_string()))
}

async fn write_managed_codex_tags(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    workdir: &str,
    managed_volume: Option<&ManagedVolume>,
    repo: Option<&str>,
    pty: bool,
) -> Result<()> {
    // These stable `modalrs-agent-*` tags are the only ownership metadata used by `agent codex`.
    let mut tags = vec![
        SandboxTag::new(TAG_AGENT_KIND, AgentImageKind::Codex.key()),
        SandboxTag::new(TAG_WORKDIR, workdir),
        SandboxTag::new(TAG_PTY, pty.to_string()),
    ];
    if let Some(volume) = managed_volume {
        tags.push(SandboxTag::new(TAG_VOLUME_NAME, &volume.name));
        tags.push(SandboxTag::new(
            TAG_VOLUME_MANAGED,
            volume.managed.to_string(),
        ));
    }
    if let Some(repo) = repo {
        tags.push(SandboxTag::new(TAG_REPO, repo));
    }
    sandbox.set_tags(client, tags).await?;
    Ok(())
}

async fn list_live_codex_sandboxes(
    client: &mut ModalClient,
    environment: &str,
) -> Result<Vec<SandboxInfo>> {
    let sandboxes = client
        .sandbox()
        .list(SandboxListOptions {
            app_id: None,
            environment_name: Some(environment.to_string()),
            include_finished: false,
            before_timestamp: None,
            tags: vec![SandboxTag::new(TAG_AGENT_KIND, AgentImageKind::Codex.key())],
        })
        .await?;
    Ok(filter_managed_codex_sandboxes(sandboxes))
}

fn filter_managed_codex_sandboxes(sandboxes: Vec<SandboxInfo>) -> Vec<SandboxInfo> {
    sandboxes
        .into_iter()
        .filter(|sandbox| {
            tag_value(&sandbox.tags, TAG_AGENT_KIND) == Some(AgentImageKind::Codex.key())
        })
        .collect()
}

enum VolumeCleanupAction {
    Delete(String),
    Skip(String),
}

fn volume_cleanup_action(
    sandbox_id: &str,
    tags: &[SandboxTag],
    live_sandboxes: &[SandboxInfo],
    target_sandbox_ids: &[String],
) -> VolumeCleanupAction {
    let Some(volume_name) = tag_value(tags, TAG_VOLUME_NAME) else {
        return VolumeCleanupAction::Skip(format!(
            "skipped volume cleanup for {sandbox_id}: no managed volume tag"
        ));
    };
    if tag_value(tags, TAG_VOLUME_MANAGED) != Some("true") {
        return VolumeCleanupAction::Skip(format!(
            "skipped volume cleanup for {sandbox_id}: volume `{volume_name}` was reused"
        ));
    }
    let shared_elsewhere = live_sandboxes.iter().any(|sandbox| {
        sandbox.id != sandbox_id
            && !target_sandbox_ids
                .iter()
                .any(|target_id| target_id == &sandbox.id)
            && tag_value(&sandbox.tags, TAG_VOLUME_NAME) == Some(volume_name)
    });
    if shared_elsewhere {
        return VolumeCleanupAction::Skip(format!(
            "skipped volume cleanup for {sandbox_id}: volume `{volume_name}` is still attached to another running sandbox"
        ));
    }
    VolumeCleanupAction::Delete(volume_name.to_string())
}

fn resolve_up_workdir(repo: Option<&str>, explicit_workdir: Option<&str>) -> Result<String> {
    if let Some(workdir) = normalize_optional_value(explicit_workdir) {
        return Ok(normalize_absolute_path(workdir));
    }
    if let Some(repo) = normalize_optional_value(repo) {
        let parts = repo
            .split('/')
            .filter(|part| !part.trim().is_empty())
            .collect::<Vec<_>>();
        if parts.len() < 2 {
            bail!("expected `OWNER/REPO` for `--repo`, got `{repo}`");
        }
        let repo_name = parts
            .last()
            .copied()
            .unwrap_or_default()
            .trim_end_matches(".git");
        if repo_name.is_empty() {
            bail!("expected a non-empty repository name in `--repo {repo}`");
        }
        return Ok(format!("/{repo_name}"));
    }
    Ok(DEFAULT_WORKDIR.to_string())
}

fn normalize_absolute_path(path: &str) -> String {
    let trimmed = path.trim().trim_end_matches('/');
    if trimmed.is_empty() || trimmed == "/" {
        return "/".to_string();
    }
    if trimmed.starts_with('/') {
        trimmed.to_string()
    } else {
        format!("/{trimmed}")
    }
}

fn normalize_values(values: &[String]) -> Vec<String> {
    let mut normalized = Vec::new();
    for value in values {
        let trimmed = value.trim();
        if trimmed.is_empty() || normalized.iter().any(|existing| existing == trimmed) {
            continue;
        }
        normalized.push(trimmed.to_string());
    }
    normalized
}

fn normalize_optional_value(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

fn tag_value<'a>(tags: &'a [SandboxTag], name: &str) -> Option<&'a str> {
    tags.iter()
        .find(|tag| tag.name == name)
        .map(|tag| tag.value.as_str())
}

fn is_not_found_error(err: &modal_rs::Error) -> bool {
    matches!(err, modal_rs::Error::Status(status) if format!("{:?}", status.code()) == "NotFound")
}

fn is_output_expired_error(err: &modal_rs::Error) -> bool {
    err.to_string().to_ascii_lowercase().contains("expired")
}

fn write_exec_output(buffer: Option<&[u8]>, stderr: bool) -> Result<()> {
    let Some(buffer) = buffer else {
        return Ok(());
    };
    if stderr {
        let mut handle = io::stderr().lock();
        handle.write_all(buffer)?;
        handle.flush()?;
    } else {
        let mut handle = io::stdout().lock();
        handle.write_all(buffer)?;
        handle.flush()?;
    }
    Ok(())
}

fn ensure_exec_success(exit_status: SandboxExecExitStatus) -> Result<()> {
    match exit_status {
        SandboxExecExitStatus::Code(0) => Ok(()),
        SandboxExecExitStatus::Code(code) => Err(anyhow!("Codex exec exited with status {code}")),
        SandboxExecExitStatus::Signal(signal) => {
            Err(anyhow!("Codex exec terminated by signal {signal}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AgentCodexPollStatus, TAG_AGENT_KIND, TAG_VOLUME_MANAGED, TAG_VOLUME_NAME,
        codex_auth_path_from_roots, filter_managed_codex_sandboxes, resolve_codex_image_id_choice,
        resolve_up_workdir, volume_cleanup_action,
    };
    use modal_rs::{SandboxInfo, SandboxTag};
    use std::path::Path;

    #[test]
    fn agent_ops_resolve_default_codex_image_id() {
        let explicit = Some("im-explicit".to_string());
        let stored = Some("im-stored".to_string());
        let resolved = resolve_codex_image_id_choice(explicit, stored).unwrap();
        assert_eq!(resolved, "im-explicit");

        let resolved =
            resolve_codex_image_id_choice(None, Some(" im-stored ".to_string())).unwrap();
        assert_eq!(resolved, "im-stored");
    }

    #[test]
    fn agent_ops_rejects_invalid_default_codex_image_id() {
        let err = resolve_codex_image_id_choice(None, Some("bad-image".to_string())).unwrap_err();
        assert!(err.to_string().contains("expected an image id"));
    }

    #[test]
    fn agent_ops_filters_managed_codex_sandboxes() {
        let codex = sandbox_info("sb-codex", vec![SandboxTag::new(TAG_AGENT_KIND, "codex")]);
        let other = sandbox_info(
            "sb-other",
            vec![SandboxTag::new(TAG_AGENT_KIND, "claude_code")],
        );
        let filtered = filter_managed_codex_sandboxes(vec![codex.clone(), other]);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].id, codex.id);
    }

    #[test]
    fn agent_ops_skips_reused_volume_cleanup() {
        let target_tags = vec![
            SandboxTag::new(TAG_AGENT_KIND, "codex"),
            SandboxTag::new(TAG_VOLUME_NAME, "shared"),
            SandboxTag::new(TAG_VOLUME_MANAGED, "true"),
        ];
        let other = sandbox_info(
            "sb-other",
            vec![
                SandboxTag::new(TAG_AGENT_KIND, "codex"),
                SandboxTag::new(TAG_VOLUME_NAME, "shared"),
                SandboxTag::new(TAG_VOLUME_MANAGED, "false"),
            ],
        );

        let action = volume_cleanup_action(
            "sb-target",
            &target_tags,
            &[other],
            &["sb-target".to_string()],
        );

        match action {
            super::VolumeCleanupAction::Delete(_) => {
                panic!("expected reused volume cleanup to be skipped")
            }
            super::VolumeCleanupAction::Skip(message) => {
                assert!(message.contains("still attached"));
            }
        }
    }

    #[test]
    fn agent_ops_resolves_repo_workdir_from_slug() {
        let workdir = resolve_up_workdir(Some("thehumanworks/modal-rs"), None).unwrap();
        assert_eq!(workdir, "/modal-rs");
    }

    #[test]
    fn agent_ops_poll_status_is_comparable() {
        assert_eq!(AgentCodexPollStatus::Pending, AgentCodexPollStatus::Pending);
    }

    #[test]
    fn agent_ops_prefers_codex_home_for_auth_path() {
        let resolved = codex_auth_path_from_roots(
            Some(Path::new("/tmp/custom-codex")),
            Some(Path::new("/Users/tester")),
        )
        .unwrap();
        assert_eq!(resolved, Path::new("/tmp/custom-codex/auth.json"));
    }

    #[test]
    fn agent_ops_falls_back_to_home_for_auth_path() {
        let resolved = codex_auth_path_from_roots(None, Some(Path::new("/Users/tester"))).unwrap();
        assert_eq!(resolved, Path::new("/Users/tester/.codex/auth.json"));
    }

    fn sandbox_info(id: &str, tags: Vec<SandboxTag>) -> SandboxInfo {
        SandboxInfo {
            id: id.to_string(),
            name: None,
            created_at: 0.0,
            task_info: None,
            app_id: None,
            tags,
            resource_info: None,
            regions: Vec::new(),
            image_id: None,
            timeout_secs: None,
            idle_timeout_secs: None,
        }
    }
}
