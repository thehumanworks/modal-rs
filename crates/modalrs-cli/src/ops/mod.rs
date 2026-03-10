pub mod agent;
pub mod auth_config;
mod files;
pub mod image;
pub mod shell;
mod ssh_config;

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Result, anyhow};
use futures_util::StreamExt;
use modal_rs::app::AppListOptions;
use modal_rs::{
    App, AppLogsOptions, AppOptions, AppStopSource, ClusterListOptions, ContainerExecOptions,
    ContainerExecOutputOption, ContainerExecOutputOptions, ContainerListOptions, ContainerPtyInfo,
    DictCreateOptions, DictDeleteOptions, DictListOptions, FunctionCall, Image, ModalClient,
    QueueClearOptions, QueueCreateOptions, QueueDeleteOptions, QueueGetOptions,
    QueueIterateOptions, QueueLenOptions, QueueListOptions, QueuePutOptions, SandboxFilesystem,
    SandboxInfo, SandboxListOptions, SandboxLogsOptions, SandboxOptions, SandboxSshInfo,
    SandboxSshOptions, SandboxTag, SecretDeleteOptions, SecretFromNameOptions, SecretInfo,
    SecretListOptions, VolumeCopyOptions, VolumeDownloadOptions, VolumeFileEntry,
    VolumeListFilesOptions, VolumeListOptions, VolumeRemoveOptions, VolumeUploadFile,
    VolumeUploadOptions, WorkspaceBillingReportOptions,
};
use prost_types::Timestamp;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::ops::files::{
    DownloadFile, collect_upload_files, is_stdout_destination, relative_remote_path,
    write_downloaded_tree, write_local_output, write_stdout, write_zip_archive,
};

const DEFAULT_SSH_PUBKEY_RELATIVE_PATHS: &[&str] = &[".ssh/id_ed25519.pub", ".ssh/id_rsa.pub"];
const DEFAULT_SSH_IDENTITY_FILE_RELATIVE_PATH: &str = ".ssh/id_ed25519";
const DEFAULT_SSH_IDENTITY_FILE_DISPLAY_PATH: &str = "~/.ssh/id_ed25519";

#[derive(Debug, Clone, Serialize)]
pub struct AppSummary {
    pub id: String,
    pub name: String,
    pub environment: String,
    pub description: Option<String>,
    pub state: String,
    pub created_at: Option<f64>,
    pub stopped_at: Option<f64>,
    pub running_tasks: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppHistoryEntry {
    pub app_id: String,
    pub version: u32,
    pub deployed_at: Option<f64>,
    pub deployed_by: Option<String>,
    pub tag: Option<String>,
    pub rollback_version: Option<u32>,
    pub rollback_allowed: bool,
    pub client_version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DictSummary {
    pub id: String,
    pub name: Option<String>,
    pub created_at: Option<f64>,
    pub created_by: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DictItem {
    pub key: Value,
    pub value: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub message: String,
    pub timestamp: f64,
    pub file_descriptor: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogBatch {
    pub entries: Vec<LogEntry>,
    pub next_cursor: Option<String>,
    pub eof: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SandboxSummary {
    pub id: String,
    pub name: Option<String>,
    pub app_id: Option<String>,
    pub created_at: f64,
    pub task_id: Option<String>,
    pub tags: Vec<(String, String)>,
    pub regions: Vec<String>,
    pub image_id: Option<String>,
    pub timeout_secs: Option<u32>,
    pub idle_timeout_secs: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TunnelSummary {
    pub container_port: u32,
    pub host: String,
    pub port: u32,
    pub unencrypted_host: Option<String>,
    pub unencrypted_port: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct QueueSummary {
    pub id: String,
    pub name: Option<String>,
    pub environment: String,
    pub created_at: Option<f64>,
    pub created_by: Option<String>,
    pub num_partitions: i32,
    pub total_size: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ContainerSummary {
    pub task_id: String,
    pub app_id: String,
    pub app_description: Option<String>,
    pub started_at: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ContainerExecLine {
    pub file_descriptor: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ContainerExecResult {
    pub lines: Vec<ContainerExecLine>,
    pub exit_code: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClusterSummary {
    pub cluster_id: String,
    pub app_id: String,
    pub task_ids: Vec<String>,
    pub started_at: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceBillingSummary {
    pub object_id: String,
    pub description: String,
    pub environment_name: String,
    pub interval_unix_secs: Option<i64>,
    pub cost: String,
    pub tags: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VolumeSummary {
    pub id: String,
    pub name: Option<String>,
    pub environment: Option<String>,
    pub version: Option<String>,
    pub read_only: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct NetworkFileSystemSummary {
    pub id: String,
    pub name: Option<String>,
    pub created_at: Option<f64>,
    pub cloud_provider: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SecretSummary {
    pub id: String,
    pub name: Option<String>,
    pub created_at: Option<f64>,
    pub created_by: Option<String>,
    pub last_used_at: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EnvironmentSummary {
    pub id: String,
    pub name: String,
    pub webhook_suffix: Option<String>,
    pub created_at: Option<f64>,
    pub is_default: bool,
    pub is_managed: bool,
    pub max_concurrent_tasks: Option<i32>,
    pub max_concurrent_gpus: Option<i32>,
    pub current_concurrent_tasks: i32,
    pub current_concurrent_gpus: i32,
}

#[derive(Debug, Clone)]
pub struct SandboxUpInput {
    pub app_name: String,
    pub image_id: String,
    pub agent_name: Option<String>,
    pub name: Option<String>,
    pub encrypted_ports: Vec<u32>,
    pub unencrypted_ports: Vec<u32>,
    pub h2_ports: Vec<u32>,
    pub secret_names: Vec<String>,
    pub ensure_ssh_port: bool,
}

#[derive(Debug, Clone)]
pub struct SandboxSshInput {
    pub pubkey_sources: Vec<String>,
    pub env_keys: Vec<String>,
    pub identity_file: Option<String>,
    pub use_default_pubkey_sources: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum FunctionCallPollStatus {
    Pending,
    Completed,
    Expired,
}

#[derive(Debug, Clone, Serialize)]
pub struct FunctionCallPollResult<T> {
    pub function_id: String,
    pub status: FunctionCallPollStatus,
    pub result: Option<T>,
}

const SANDBOX_AGENT_TAG_NAME: &str = "modalrs-agent-kind";

pub async fn list_apps(client: &mut ModalClient, environment: &str) -> Result<Vec<AppSummary>> {
    let apps = client
        .apps()
        .list(environment, AppListOptions::default())
        .await?;
    Ok(apps
        .into_iter()
        .map(|app| AppSummary {
            id: app.id,
            name: app.name,
            environment: app.environment,
            description: app.description,
            state: format!("{:?}", app.state),
            created_at: app.created_at,
            stopped_at: app.stopped_at,
            running_tasks: app.running_tasks,
        })
        .collect())
}

pub async fn app_history(
    client: &mut ModalClient,
    environment: &str,
    app_identifier: &str,
) -> Result<Vec<AppHistoryEntry>> {
    let app = resolve_app(client, environment, app_identifier).await?;
    let history = client.apps().deployment_history(&app).await?;
    Ok(history
        .into_iter()
        .map(|entry| AppHistoryEntry {
            app_id: entry.app_id,
            version: entry.version,
            deployed_at: entry.deployed_at,
            deployed_by: entry.deployed_by,
            tag: entry.tag,
            rollback_version: entry.rollback_version,
            rollback_allowed: entry.rollback_allowed,
            client_version: entry.client_version,
        })
        .collect())
}

pub async fn app_stop(
    client: &mut ModalClient,
    environment: &str,
    app_identifier: &str,
) -> Result<()> {
    let app = resolve_app(client, environment, app_identifier).await?;
    client.apps().stop(&app, AppStopSource::Cli).await?;
    Ok(())
}

pub async fn app_rollback(
    client: &mut ModalClient,
    environment: &str,
    app_identifier: &str,
    version: Option<&str>,
) -> Result<i32> {
    let app = resolve_app(client, environment, app_identifier).await?;
    let version_number = parse_app_rollback_version(version)?;
    client.apps().rollback(&app, version_number).await?;
    Ok(version_number)
}

pub async fn app_dashboard_url(
    client: &mut ModalClient,
    environment: &str,
    app_identifier: &str,
) -> Result<String> {
    let app_id = app_id_for_dashboard(client, environment, app_identifier).await?;
    Ok(format!("https://modal.com/id/{app_id}"))
}

pub async fn app_logs_batch(
    client: &mut ModalClient,
    environment: &str,
    app_identifier: &str,
    cursor: Option<String>,
) -> Result<LogBatch> {
    let app = resolve_app(client, environment, app_identifier).await?;
    let options = AppLogsOptions {
        last_entry_id: cursor,
        ..Default::default()
    };
    let mut stream = client.apps().logs(&app, options).await?;
    let Some(batch) = stream.next_batch().await? else {
        return Ok(LogBatch {
            entries: Vec::new(),
            next_cursor: None,
            eof: true,
        });
    };
    Ok(LogBatch {
        entries: batch
            .entries
            .into_iter()
            .map(|entry| LogEntry {
                message: entry.message,
                timestamp: entry.timestamp,
                file_descriptor: format!("{:?}", entry.file_descriptor),
            })
            .collect(),
        next_cursor: batch.entry_id,
        eof: batch.eof,
    })
}

pub async fn list_sandboxes(
    client: &mut ModalClient,
    environment: &str,
    include_finished: bool,
) -> Result<Vec<SandboxSummary>> {
    let sandboxes = client
        .sandbox()
        .list(SandboxListOptions {
            app_id: None,
            environment_name: Some(environment.to_string()),
            include_finished,
            before_timestamp: None,
            tags: Vec::new(),
        })
        .await?;
    Ok(sandboxes.into_iter().map(map_sandbox_info).collect())
}

pub async fn up_sandbox(
    client: &mut ModalClient,
    environment: &str,
    input: SandboxUpInput,
) -> Result<String> {
    let SandboxUpInput {
        app_name,
        image_id,
        agent_name,
        name,
        encrypted_ports,
        unencrypted_ports,
        h2_ports,
        secret_names,
        ensure_ssh_port,
    } = input;
    let app = client
        .apps()
        .from_name(&app_name, environment, AppOptions::create_if_missing())
        .await?;
    let image = Image::from_id(image_id);
    let mut options = SandboxOptions::default();
    if let Some(name) = name {
        options = options.with_name(name);
    }
    if !encrypted_ports.is_empty() {
        options = options.with_encrypted_ports(encrypted_ports);
    }
    if !unencrypted_ports.is_empty() {
        options = options.with_unencrypted_ports(unencrypted_ports);
    }
    if !h2_ports.is_empty() {
        options = options.with_h2_ports(h2_ports);
    }
    if ensure_ssh_port {
        options = options.with_ssh_port();
    }

    let secret_names = normalize_secret_names(&secret_names);
    if !secret_names.is_empty() {
        let mut secrets = Vec::with_capacity(secret_names.len());
        for secret_name in secret_names {
            let secret = client
                .secret()
                .from_name(&secret_name, environment, SecretFromNameOptions::default())
                .await?;
            secrets.push(secret);
        }
        options = options.with_secrets(secrets);
    }
    let sandbox = client.sandbox().create(&app, &image, options).await?;
    if let Some(agent_name) = normalize_optional_value(agent_name.as_deref()) {
        sandbox
            .set_tags(
                client,
                vec![SandboxTag::new(SANDBOX_AGENT_TAG_NAME, agent_name)],
            )
            .await?;
    }
    Ok(sandbox.id().to_string())
}

pub async fn poll_function_call<Ret>(
    client: &mut ModalClient,
    function_id: &str,
) -> Result<FunctionCallPollResult<Ret>>
where
    Ret: DeserializeOwned,
{
    let mut call = FunctionCall::from_id(client, function_id).await?;
    match call.poll::<Ret>(client).await {
        Ok(Some(result)) => Ok(FunctionCallPollResult {
            function_id: function_id.to_string(),
            status: FunctionCallPollStatus::Completed,
            result: Some(result),
        }),
        Ok(None) => Ok(FunctionCallPollResult {
            function_id: function_id.to_string(),
            status: FunctionCallPollStatus::Pending,
            result: None,
        }),
        Err(err) if is_output_expired_error(&err) => Ok(FunctionCallPollResult {
            function_id: function_id.to_string(),
            status: FunctionCallPollStatus::Expired,
            result: None,
        }),
        Err(err) => Err(err.into()),
    }
}

pub async fn terminate_sandbox(client: &mut ModalClient, sandbox_id: &str) -> Result<()> {
    let sandbox = client.sandbox().from_id(sandbox_id).await?;
    sandbox.terminate(client).await?;
    Ok(())
}

pub async fn sandbox_tunnels(
    client: &mut ModalClient,
    sandbox_id: &str,
    timeout_secs: f32,
) -> Result<Vec<TunnelSummary>> {
    let sandbox = client.sandbox().from_id(sandbox_id).await?;
    let mut tunnels = sandbox
        .tunnels(client, timeout_secs)
        .await?
        .into_values()
        .collect::<Vec<_>>();
    tunnels.sort_by_key(|tunnel| tunnel.container_port);
    Ok(tunnels
        .into_iter()
        .map(|tunnel| TunnelSummary {
            container_port: tunnel.container_port,
            host: tunnel.host,
            port: tunnel.port,
            unencrypted_host: tunnel.unencrypted_host,
            unencrypted_port: tunnel.unencrypted_port,
        })
        .collect())
}

pub async fn sandbox_ssh_command(
    client: &mut ModalClient,
    sandbox_id: &str,
    input: SandboxSshInput,
) -> Result<String> {
    let ssh_info = sandbox_ssh_info(client, sandbox_id, input.clone()).await?;
    let send_env_keys = normalize_send_env_keys(&input.env_keys);
    let identity_file = resolve_ssh_identity_file(input.identity_file.as_deref());
    Ok(format_ssh_connection_command_with_options(
        &ssh_info,
        &send_env_keys,
        identity_file.as_deref(),
    ))
}

pub async fn sandbox_ssh_info(
    client: &mut ModalClient,
    sandbox_id: &str,
    input: SandboxSshInput,
) -> Result<SandboxSshInfo> {
    let sandbox = client.sandbox().from_id(sandbox_id).await?;
    let pubkey_sources =
        resolve_ssh_pubkey_sources(&input.pubkey_sources, input.use_default_pubkey_sources)?;
    let mut ssh_options = SandboxSshOptions::default();
    if !pubkey_sources.is_empty() {
        ssh_options = ssh_options.with_public_key_sources(&pubkey_sources).await?;
    }
    let send_env_keys = normalize_send_env_keys(&input.env_keys);
    if !send_env_keys.is_empty() {
        ssh_options = ssh_options.with_accept_env_keys(send_env_keys);
    }
    sandbox
        .start_ssh_tunnel(client, ssh_options)
        .await
        .map_err(Into::into)
}

pub fn upsert_modal_sandbox_ssh_entry(
    sandbox_id: &str,
    ssh_info: &SandboxSshInfo,
    identity_file: Option<&str>,
    send_env_keys: &[String],
) -> Result<()> {
    let options = ssh_config::ModalSshConfigOptions {
        identity_file: resolve_ssh_identity_file(identity_file),
        send_env_keys: normalize_send_env_keys(send_env_keys),
    };
    ssh_config::upsert_modal_sandbox_ssh_entry_with_options(sandbox_id, ssh_info, &options)
}

pub fn remove_modal_sandbox_ssh_entry(sandbox_id: &str) -> Result<bool> {
    ssh_config::remove_modal_sandbox_ssh_entry(sandbox_id)
}

pub fn cleanup_modal_sandbox_ssh_entries() -> Result<usize> {
    ssh_config::cleanup_modal_sandbox_ssh_entries()
}

pub fn list_managed_modal_sandbox_ids() -> Result<Vec<String>> {
    ssh_config::list_managed_modal_sandbox_ids()
}

pub async fn sandbox_logs_batch(
    client: &mut ModalClient,
    sandbox_id: &str,
    cursor: Option<String>,
) -> Result<LogBatch> {
    let sandbox = client.sandbox().from_id(sandbox_id).await?;
    let options = SandboxLogsOptions {
        last_entry_id: cursor,
        ..Default::default()
    };
    let mut stream = client.sandbox().logs(&sandbox, options).await?;
    let Some(batch) = stream.next_batch().await? else {
        return Ok(LogBatch {
            entries: Vec::new(),
            next_cursor: None,
            eof: true,
        });
    };
    Ok(LogBatch {
        entries: batch
            .entries
            .into_iter()
            .map(|entry| LogEntry {
                message: entry.message,
                timestamp: entry.timestamp,
                file_descriptor: format!("{:?}", entry.file_descriptor),
            })
            .collect(),
        next_cursor: batch.entry_id,
        eof: batch.eof,
    })
}

pub async fn list_dicts(client: &mut ModalClient, environment: &str) -> Result<Vec<DictSummary>> {
    let dicts = client
        .dict()
        .list(environment, DictListOptions::default())
        .await?;
    Ok(dicts
        .into_iter()
        .map(|dict| DictSummary {
            id: dict.id,
            name: dict.name,
            created_at: dict.created_at,
            created_by: dict.created_by,
        })
        .collect())
}

pub async fn create_dict(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
) -> Result<String> {
    let dict = client
        .dict()
        .create(name, environment, DictCreateOptions::create_if_missing())
        .await?;
    Ok(dict.id().to_string())
}

pub async fn clear_dict(client: &mut ModalClient, environment: &str, name: &str) -> Result<()> {
    let mut dict = client
        .dict()
        .from_name(name, environment, Default::default())
        .await?;
    dict.clear().await?;
    Ok(())
}

pub async fn delete_dict(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
    allow_missing: bool,
) -> Result<()> {
    let options = if allow_missing {
        DictDeleteOptions::allow_missing()
    } else {
        DictDeleteOptions::default()
    };
    client.dict().delete(name, environment, options).await?;
    Ok(())
}

pub async fn dict_get(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
    key: &str,
) -> Result<Option<Value>> {
    let mut dict = client
        .dict()
        .from_name(name, environment, Default::default())
        .await?;
    let key_bytes = modal_rs::pickle::encode_string_proto4(key)?;
    let value = dict.get_raw(&key_bytes).await?;
    Ok(value.map(|bytes| decode_pickle_to_json_value(&bytes)))
}

pub async fn dict_items(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
) -> Result<Vec<DictItem>> {
    let mut dict = client
        .dict()
        .from_name(name, environment, Default::default())
        .await?;
    let mut stream = dict.contents().await?;
    let mut items = Vec::new();
    while let Some(item) = stream.next().await {
        let (key, value) = item?;
        items.push(DictItem {
            key: decode_pickle_to_json_value(&key),
            value: decode_pickle_to_json_value(&value),
        });
    }
    Ok(items)
}

pub async fn list_containers(
    client: &mut ModalClient,
    environment: &str,
) -> Result<Vec<ContainerSummary>> {
    let containers = client
        .containers()
        .list(ContainerListOptions::default().with_environment(environment))
        .await?;
    Ok(containers
        .into_iter()
        .map(|container| ContainerSummary {
            task_id: container.task_id,
            app_id: container.app_id.unwrap_or_default(),
            app_description: container.app_description,
            started_at: container.started_at,
        })
        .collect())
}

pub async fn container_logs_batch(
    client: &mut ModalClient,
    environment: &str,
    container_id: &str,
    cursor: Option<String>,
) -> Result<LogBatch> {
    let target = resolve_container_log_target(client, environment, container_id).await?;
    let options = AppLogsOptions {
        last_entry_id: cursor,
        task_id: target.task_id,
        sandbox_id: target.sandbox_id,
        ..Default::default()
    };
    let mut stream = client.apps().logs(&target.app, options).await?;
    let Some(batch) = stream.next_batch().await? else {
        return Ok(LogBatch {
            entries: Vec::new(),
            next_cursor: None,
            eof: true,
        });
    };
    Ok(LogBatch {
        entries: batch
            .entries
            .into_iter()
            .map(|entry| LogEntry {
                message: entry.message,
                timestamp: entry.timestamp,
                file_descriptor: format!("{:?}", entry.file_descriptor),
            })
            .collect(),
        next_cursor: batch.entry_id,
        eof: batch.eof,
    })
}

pub async fn container_exec(
    client: &mut ModalClient,
    container_id: &str,
    command: Vec<String>,
    pty: bool,
) -> Result<ContainerExecResult> {
    let mut options = ContainerExecOptions::default()
        .with_command(command)
        .with_stdout_output(ContainerExecOutputOption::Pipe)
        .with_stderr_output(ContainerExecOutputOption::Pipe);
    if pty {
        options = options.with_pty(ContainerPtyInfo::shell(24, 80));
    }
    let session = client.containers().exec(container_id, options).await?;
    let mut output = client
        .containers()
        .output(
            &session,
            ContainerExecOutputOptions::default().with_raw_bytes(true),
        )
        .await?;
    let mut lines = Vec::new();
    let mut exit_code = None;
    while let Some(chunk) = output.next_chunk().await? {
        if chunk.exit_code.is_some() {
            exit_code = chunk.exit_code;
        }
        for item in chunk.items {
            lines.push(ContainerExecLine {
                file_descriptor: format!("{:?}", item.file_descriptor),
                message: String::from_utf8_lossy(&item.data).to_string(),
            });
        }
    }
    let exit_code = if let Some(code) = exit_code {
        code
    } else {
        let wait_result = client.containers().wait(&session, 55.0).await?;
        wait_result.exit_code.unwrap_or(1)
    };
    Ok(ContainerExecResult { lines, exit_code })
}

pub async fn stop_container(client: &mut ModalClient, container_id: &str) -> Result<()> {
    client.containers().stop(container_id).await?;
    Ok(())
}

pub async fn list_clusters(
    client: &mut ModalClient,
    environment: &str,
) -> Result<Vec<ClusterSummary>> {
    let clusters = client
        .clusters()
        .list(ClusterListOptions::default().with_environment(environment))
        .await?;
    Ok(clusters
        .into_iter()
        .map(|cluster| ClusterSummary {
            cluster_id: cluster.id,
            app_id: cluster.app_id.unwrap_or_default(),
            task_ids: cluster.nodes.into_iter().map(|n| n.task_id).collect(),
            started_at: cluster.started_at,
        })
        .collect())
}

pub async fn cluster_exec(
    client: &mut ModalClient,
    cluster_id: &str,
    rank: usize,
    command: Vec<String>,
    pty: bool,
) -> Result<ContainerExecResult> {
    let cluster = client.clusters().get(cluster_id).await?;
    if rank >= cluster.nodes.len() {
        return Err(anyhow!(
            "cluster '{}' has {} node(s); rank {} is out of bounds",
            cluster_id,
            cluster.nodes.len(),
            rank
        ));
    }
    let task_id = cluster.nodes[rank].task_id.clone();
    container_exec(client, &task_id, command, pty).await
}

pub async fn workspace_billing_report(
    client: &mut ModalClient,
    resolution: Option<&str>,
    tags: &[String],
) -> Result<Vec<WorkspaceBillingSummary>> {
    let mut options = WorkspaceBillingReportOptions::default();
    options = options.with_resolution(normalize_billing_resolution(resolution));
    let end_timestamp = current_timestamp();
    let start_timestamp = Timestamp {
        seconds: end_timestamp.seconds.saturating_sub(30 * 24 * 60 * 60),
        nanos: end_timestamp.nanos,
    };
    options = options
        .with_start_timestamp(start_timestamp)
        .with_end_timestamp(end_timestamp);
    let normalized_tags = tags
        .iter()
        .map(|tag| tag.trim())
        .filter(|tag| !tag.is_empty())
        .map(ToOwned::to_owned)
        .collect::<Vec<_>>();
    if !normalized_tags.is_empty() {
        options = options.with_tag_names(normalized_tags);
    }

    let report = client.workspace().billing_report(options).await?;
    Ok(report
        .into_iter()
        .map(|entry| WorkspaceBillingSummary {
            object_id: entry.object_id,
            description: entry.description,
            environment_name: entry.environment_name,
            interval_unix_secs: entry.interval.map(|timestamp| timestamp.seconds),
            cost: entry.cost,
            tags: entry.tags,
        })
        .collect())
}

fn normalize_billing_resolution(resolution: Option<&str>) -> String {
    resolution
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "d".to_string())
}

fn current_timestamp() -> Timestamp {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_else(|_| Duration::from_secs(0));
    Timestamp {
        seconds: now.as_secs() as i64,
        nanos: now.subsec_nanos() as i32,
    }
}

pub async fn list_queues(client: &mut ModalClient, environment: &str) -> Result<Vec<QueueSummary>> {
    let queues = client
        .queue()
        .list(environment, QueueListOptions::default())
        .await?;
    Ok(queues
        .into_iter()
        .map(|queue| QueueSummary {
            id: queue.id,
            name: queue.name,
            environment: queue.environment,
            created_at: queue.created_at,
            created_by: queue.created_by,
            num_partitions: queue.num_partitions,
            total_size: queue.total_size,
        })
        .collect())
}

pub async fn create_queue(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
) -> Result<String> {
    let queue = client
        .queue()
        .create(name, environment, QueueCreateOptions::default())
        .await?;
    Ok(queue.id().to_string())
}

pub async fn delete_queue(client: &mut ModalClient, environment: &str, name: &str) -> Result<()> {
    client
        .queue()
        .delete(name, environment, QueueDeleteOptions::default())
        .await?;
    Ok(())
}

pub async fn clear_queue(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
    partition: Option<&str>,
    all: bool,
) -> Result<()> {
    let mut queue = client
        .queue()
        .from_name(name, environment, Default::default())
        .await?;
    let options = match (all, partition) {
        (true, _) => QueueClearOptions::all_partitions(),
        (false, Some(partition)) => QueueClearOptions::default().with_partition(partition),
        (false, None) => QueueClearOptions::default(),
    };
    queue.clear(options).await?;
    Ok(())
}

pub async fn queue_peek(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
    n: usize,
    partition: Option<&str>,
) -> Result<Vec<Value>> {
    let queue = client
        .queue()
        .from_name(name, environment, Default::default())
        .await?;
    let mut stream = queue.iterate::<Value>(
        partition
            .map(|partition| QueueIterateOptions::default().with_partition(partition))
            .unwrap_or_default(),
    )?;
    let mut items = Vec::new();
    while let Some(item) = stream.next().await {
        items.push(item?);
        if items.len() >= n {
            break;
        }
    }
    Ok(items)
}

pub async fn queue_len(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
    partition: Option<&str>,
    total: bool,
) -> Result<u64> {
    let mut queue = client
        .queue()
        .from_name(name, environment, Default::default())
        .await?;
    let options = match (total, partition) {
        (true, _) => QueueLenOptions::total(),
        (false, Some(partition)) => QueueLenOptions::default().with_partition(partition),
        (false, None) => QueueLenOptions::default(),
    };
    queue.len(options).await.map_err(Into::into)
}

pub async fn queue_get(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
    partition: Option<&str>,
    block: bool,
    timeout_secs: Option<f64>,
) -> Result<Option<Value>> {
    let mut queue = client
        .queue()
        .from_name(name, environment, Default::default())
        .await?;
    let mut options = if block {
        QueueGetOptions::blocking()
    } else {
        QueueGetOptions::non_blocking()
    };
    if let Some(partition) = partition {
        options = options.with_partition(partition);
    }
    if let Some(timeout_secs) = timeout_secs {
        options = options.with_timeout(Duration::from_secs_f64(timeout_secs));
    }
    queue.get(options).await.map_err(Into::into)
}

pub async fn queue_put(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
    value: &Value,
    partition: Option<&str>,
) -> Result<()> {
    let mut queue = client
        .queue()
        .from_name(
            name,
            environment,
            modal_rs::QueueFromNameOptions::create_if_missing(),
        )
        .await?;
    let mut options = QueuePutOptions::default();
    if let Some(partition) = partition {
        options = options.with_partition(partition);
    }
    queue.put(value, options).await?;
    Ok(())
}

pub async fn list_volumes(
    client: &mut ModalClient,
    environment: &str,
) -> Result<Vec<VolumeSummary>> {
    let volumes = client
        .volume()
        .list(environment, VolumeListOptions::default())
        .await?;
    Ok(volumes
        .into_iter()
        .map(|volume| VolumeSummary {
            id: volume.id().to_string(),
            name: volume.name().map(ToOwned::to_owned),
            environment: volume.environment().map(ToOwned::to_owned),
            version: volume.version().map(|value| format!("{:?}", value)),
            read_only: volume.is_read_only(),
        })
        .collect())
}

pub async fn create_volume(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
    allow_existing: bool,
) -> Result<String> {
    let options = if allow_existing {
        modal_rs::VolumeCreateOptions::allow_existing().with_version(modal_rs::VolumeFsVersion::V2)
    } else {
        modal_rs::VolumeCreateOptions::default().with_version(modal_rs::VolumeFsVersion::V2)
    };
    let volume = client.volume().create(name, environment, options).await?;
    Ok(volume.id().to_string())
}

pub async fn delete_volume(client: &mut ModalClient, environment: &str, name: &str) -> Result<()> {
    client
        .volume()
        .delete(name, environment, modal_rs::VolumeDeleteOptions::default())
        .await?;
    Ok(())
}

pub async fn rename_volume(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
    new_name: &str,
) -> Result<String> {
    let volume = client
        .volume()
        .from_name(name, environment, Default::default())
        .await?;
    let renamed = client.volume().rename(&volume, new_name).await?;
    Ok(renamed.name().unwrap_or(new_name).to_string())
}

pub async fn volume_ls(
    client: &mut ModalClient,
    environment: &str,
    volume_name: &str,
    path: &str,
    recursive: bool,
) -> Result<Vec<VolumeFileEntry>> {
    let volume = client
        .volume()
        .from_name(volume_name, environment, Default::default())
        .await?;
    client
        .volume()
        .list_files(
            volume.id(),
            path,
            VolumeListFilesOptions::default().with_recursive(recursive),
        )
        .await
        .map_err(Into::into)
}

pub async fn volume_get(
    client: &mut ModalClient,
    environment: &str,
    volume_name: &str,
    remote_path: &str,
    local_destination: &Path,
    zip: bool,
    overwrite: bool,
) -> Result<()> {
    let volume = client
        .volume()
        .from_name(volume_name, environment, Default::default())
        .await?;

    let file_result = client
        .volume()
        .get_file(&volume, remote_path, VolumeDownloadOptions::default())
        .await;
    if let Ok(bytes) = file_result {
        if zip {
            return Err(anyhow!("--zip requires a directory remote path"));
        }
        if is_stdout_destination(local_destination) {
            return write_stdout(&bytes);
        }
        write_local_output(local_destination, &bytes, overwrite)?;
        return Ok(());
    }

    if is_stdout_destination(local_destination) {
        return Err(anyhow!(
            "cannot write a directory download to stdout; use a local path instead"
        ));
    }
    let entries = client
        .volume()
        .list_files(
            volume.id(),
            remote_path,
            VolumeListFilesOptions::default().with_recursive(true),
        )
        .await?;
    let files = collect_volume_download_files(client, &volume, remote_path, entries).await?;
    if zip {
        write_zip_archive(local_destination, &files, overwrite)?;
    } else {
        write_downloaded_tree(local_destination, &files, overwrite)?;
    }
    Ok(())
}

pub async fn volume_put(
    client: &mut ModalClient,
    environment: &str,
    volume_name: &str,
    local_path: &Path,
    remote_path: &str,
    overwrite: bool,
) -> Result<()> {
    let volume = client
        .volume()
        .from_name(volume_name, environment, Default::default())
        .await?;
    let files = collect_upload_files(local_path, remote_path)?
        .into_iter()
        .map(|file| VolumeUploadFile::new(file.remote_path, file.data))
        .collect::<Vec<_>>();
    client
        .volume()
        .upload(
            &volume,
            files,
            VolumeUploadOptions::default().with_overwrite(overwrite),
        )
        .await?;
    Ok(())
}

pub async fn volume_rm(
    client: &mut ModalClient,
    environment: &str,
    volume_name: &str,
    path: &str,
    recursive: bool,
) -> Result<()> {
    let volume = client
        .volume()
        .from_name(volume_name, environment, Default::default())
        .await?;
    let options = if recursive {
        VolumeRemoveOptions::recursive()
    } else {
        VolumeRemoveOptions::default()
    };
    client.volume().remove(&volume, path, options).await?;
    Ok(())
}

pub async fn volume_cp(
    client: &mut ModalClient,
    environment: &str,
    volume_name: &str,
    src_paths: Vec<String>,
    dst_path: String,
    recursive: bool,
) -> Result<()> {
    let volume = client
        .volume()
        .from_name(volume_name, environment, Default::default())
        .await?;
    let options = if recursive {
        VolumeCopyOptions::recursive()
    } else {
        VolumeCopyOptions::default()
    };
    client
        .volume()
        .copy(&volume, src_paths, dst_path, options)
        .await?;
    Ok(())
}

pub async fn list_network_file_systems(
    client: &mut ModalClient,
    environment: &str,
) -> Result<Vec<NetworkFileSystemSummary>> {
    let items = client.network_file_system().list(environment).await?;
    Ok(items
        .into_iter()
        .map(|item| NetworkFileSystemSummary {
            id: item.id,
            name: item.name,
            created_at: item.created_at,
            cloud_provider: format!("{:?}", item.cloud_provider),
        })
        .collect())
}

pub async fn create_network_file_system(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
    allow_existing: bool,
) -> Result<String> {
    let options = if allow_existing {
        modal_rs::NetworkFileSystemCreateOptions::allow_existing()
    } else {
        modal_rs::NetworkFileSystemCreateOptions::default()
    };
    let nfs = client
        .network_file_system()
        .create(name, environment, options)
        .await?;
    Ok(nfs.id().to_string())
}

pub async fn delete_network_file_system(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
) -> Result<()> {
    client
        .network_file_system()
        .delete(name, environment)
        .await?;
    Ok(())
}

pub async fn nfs_ls(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
    path: &str,
) -> Result<Vec<modal_rs::NetworkFileSystemFileEntry>> {
    let nfs = client
        .network_file_system()
        .from_name(name, environment, Default::default())
        .await?;
    client
        .network_file_system()
        .list_files(&nfs, path)
        .await
        .map_err(Into::into)
}

pub async fn nfs_get(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
    remote_path: &str,
    local_destination: &Path,
    zip: bool,
    overwrite: bool,
) -> Result<()> {
    let nfs = client
        .network_file_system()
        .from_name(name, environment, Default::default())
        .await?;

    let file_result = client
        .network_file_system()
        .read_file(&nfs, remote_path)
        .await;
    if let Ok(bytes) = file_result {
        if zip {
            return Err(anyhow!("--zip requires a directory remote path"));
        }
        if is_stdout_destination(local_destination) {
            return write_stdout(&bytes);
        }
        write_local_output(local_destination, &bytes, overwrite)?;
        return Ok(());
    }

    if is_stdout_destination(local_destination) {
        return Err(anyhow!(
            "cannot write a directory download to stdout; use a local path instead"
        ));
    }

    let entries = client
        .network_file_system()
        .list_files(&nfs, remote_path)
        .await?;
    let files = collect_nfs_download_files(client, &nfs, remote_path, entries).await?;
    if zip {
        write_zip_archive(local_destination, &files, overwrite)?;
    } else {
        write_downloaded_tree(local_destination, &files, overwrite)?;
    }
    Ok(())
}

pub async fn nfs_put(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
    local_path: &Path,
    remote_path: &str,
) -> Result<()> {
    let nfs = client
        .network_file_system()
        .from_name(name, environment, Default::default())
        .await?;
    let files = collect_upload_files(local_path, remote_path)?;
    for file in files {
        client
            .network_file_system()
            .write_file(
                &nfs,
                modal_rs::NetworkFileSystemUploadFile::new(file.remote_path, file.data),
            )
            .await?;
    }
    Ok(())
}

pub async fn nfs_rm(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
    path: &str,
    recursive: bool,
) -> Result<()> {
    let nfs = client
        .network_file_system()
        .from_name(name, environment, Default::default())
        .await?;
    let options = if recursive {
        modal_rs::NetworkFileSystemRemoveOptions::recursive()
    } else {
        modal_rs::NetworkFileSystemRemoveOptions::default()
    };
    client
        .network_file_system()
        .remove_file(&nfs, path, options)
        .await?;
    Ok(())
}

pub async fn sandbox_fs_ls(
    client: &mut ModalClient,
    sandbox_id: &str,
    path: &str,
) -> Result<Vec<String>> {
    let mut filesystem = resolve_sandbox_filesystem(client, sandbox_id).await?;
    let mut entries = filesystem
        .ls(path)
        .await?
        .into_iter()
        .map(|entry| modal_rs::sandbox_filesystem::join_ls_entry(path, &entry))
        .collect::<Vec<_>>();
    entries.sort();
    Ok(entries)
}

pub async fn sandbox_fs_mkdir(
    client: &mut ModalClient,
    sandbox_id: &str,
    path: &str,
    parents: bool,
) -> Result<()> {
    let mut filesystem = resolve_sandbox_filesystem(client, sandbox_id).await?;
    filesystem.mkdir(path, parents).await?;
    Ok(())
}

pub async fn sandbox_fs_rm(
    client: &mut ModalClient,
    sandbox_id: &str,
    path: &str,
    recursive: bool,
) -> Result<()> {
    let mut filesystem = resolve_sandbox_filesystem(client, sandbox_id).await?;
    filesystem.rm(path, recursive).await?;
    Ok(())
}

pub async fn sandbox_fs_put(
    client: &mut ModalClient,
    sandbox_id: &str,
    local_path: &Path,
    remote_path: &str,
    overwrite: bool,
) -> Result<()> {
    let mut filesystem = resolve_sandbox_filesystem(client, sandbox_id).await?;
    let files = collect_upload_files(local_path, remote_path)?;
    for file in files {
        filesystem
            .write_file(&file.remote_path, &file.data, overwrite)
            .await?;
    }
    Ok(())
}

pub async fn sandbox_fs_get(
    client: &mut ModalClient,
    sandbox_id: &str,
    remote_path: &str,
    local_destination: &Path,
    zip: bool,
    overwrite: bool,
) -> Result<()> {
    let mut filesystem = resolve_sandbox_filesystem(client, sandbox_id).await?;

    let file_result = filesystem.read_file(remote_path).await;
    if let Ok(bytes) = file_result {
        if zip {
            return Err(anyhow!("--zip requires a directory remote path"));
        }
        if is_stdout_destination(local_destination) {
            return write_stdout(&bytes);
        }
        write_local_output(local_destination, &bytes, overwrite)?;
        return Ok(());
    }

    if is_stdout_destination(local_destination) {
        return Err(anyhow!(
            "cannot write a directory download to stdout; use a local path instead"
        ));
    }
    let files = collect_sandbox_download_files(&mut filesystem, remote_path).await?;
    if zip {
        write_zip_archive(local_destination, &files, overwrite)?;
    } else {
        write_downloaded_tree(local_destination, &files, overwrite)?;
    }
    Ok(())
}

pub async fn list_secrets(
    client: &mut ModalClient,
    environment: &str,
) -> Result<Vec<SecretSummary>> {
    let secrets = client
        .secret()
        .list(environment, SecretListOptions::default())
        .await?;
    Ok(secrets.into_iter().map(map_secret).collect())
}

pub async fn create_secret(
    client: &mut ModalClient,
    environment: &str,
    name: &str,
    items: HashMap<String, String>,
) -> Result<String> {
    let secret = client.secret().upsert(name, items, environment).await?;
    Ok(secret.id().to_string())
}

pub async fn delete_secret(client: &mut ModalClient, environment: &str, name: &str) -> Result<()> {
    client
        .secret()
        .delete(name, environment, SecretDeleteOptions::default())
        .await?;
    Ok(())
}

pub async fn list_environments(client: &mut ModalClient) -> Result<Vec<EnvironmentSummary>> {
    let environments = client.environments().list().await?;
    Ok(environments
        .into_iter()
        .map(|environment| EnvironmentSummary {
            id: environment.id,
            name: environment.name,
            webhook_suffix: environment.webhook_suffix,
            created_at: environment.created_at,
            is_default: environment.is_default,
            is_managed: environment.is_managed,
            max_concurrent_tasks: environment.max_concurrent_tasks,
            max_concurrent_gpus: environment.max_concurrent_gpus,
            current_concurrent_tasks: environment.current_concurrent_tasks,
            current_concurrent_gpus: environment.current_concurrent_gpus,
        })
        .collect())
}

pub async fn create_environment(client: &mut ModalClient, name: &str) -> Result<()> {
    client.environments().create(name).await?;
    Ok(())
}

pub async fn update_environment(
    client: &mut ModalClient,
    current_name: &str,
    new_name: Option<&str>,
    webhook_suffix: Option<&str>,
) -> Result<EnvironmentSummary> {
    let mut options = modal_rs::EnvironmentUpdateOptions::default();
    if let Some(new_name) = new_name {
        options = options.with_name(new_name.to_string());
    }
    if let Some(webhook_suffix) = webhook_suffix {
        options = options.with_webhook_suffix(webhook_suffix.to_string());
    }
    let environment = client.environments().update(current_name, options).await?;
    Ok(EnvironmentSummary {
        id: environment.id,
        name: environment.name,
        webhook_suffix: environment.webhook_suffix,
        created_at: environment.created_at,
        is_default: environment.is_default,
        is_managed: environment.is_managed,
        max_concurrent_tasks: environment.max_concurrent_tasks,
        max_concurrent_gpus: environment.max_concurrent_gpus,
        current_concurrent_tasks: environment.current_concurrent_tasks,
        current_concurrent_gpus: environment.current_concurrent_gpus,
    })
}

pub async fn delete_environment(client: &mut ModalClient, name: &str) -> Result<()> {
    client.environments().delete(name).await?;
    Ok(())
}

fn map_secret(secret: SecretInfo) -> SecretSummary {
    SecretSummary {
        id: secret.id,
        name: secret.name,
        created_at: secret.created_at,
        created_by: secret.created_by,
        last_used_at: secret.last_used_at,
    }
}

fn map_sandbox_info(info: SandboxInfo) -> SandboxSummary {
    SandboxSummary {
        id: info.id,
        name: info.name,
        app_id: info.app_id,
        created_at: info.created_at,
        task_id: info.task_info.map(|task| task.id),
        tags: info
            .tags
            .into_iter()
            .map(|tag| (tag.name, tag.value))
            .collect(),
        regions: info.regions,
        image_id: info.image_id,
        timeout_secs: info.timeout_secs,
        idle_timeout_secs: info.idle_timeout_secs,
    }
}

#[derive(Debug, Clone)]
struct ContainerLogTarget {
    app: App,
    task_id: Option<String>,
    sandbox_id: Option<String>,
}

fn parse_app_rollback_version(version: Option<&str>) -> Result<i32> {
    let Some(version) = version else {
        return Ok(-1);
    };
    let trimmed = version.trim();
    if trimmed.is_empty() {
        return Ok(-1);
    }
    if let Some(value) = trimmed.strip_prefix('v') {
        return value
            .parse::<i32>()
            .map_err(|_| anyhow!("invalid version specifier '{}'", version));
    }
    trimmed
        .parse::<i32>()
        .map_err(|_| anyhow!("invalid version specifier '{}'", version))
}

async fn app_id_for_dashboard(
    client: &mut ModalClient,
    environment: &str,
    app_identifier: &str,
) -> Result<String> {
    let trimmed = app_identifier.trim();
    if trimmed.is_empty() {
        return Err(anyhow!("app identifier cannot be empty"));
    }
    if trimmed.starts_with("ap-") {
        return Ok(trimmed.to_string());
    }
    let app = resolve_app(client, environment, trimmed).await?;
    Ok(app.id)
}

async fn resolve_container_log_target(
    client: &mut ModalClient,
    environment: &str,
    container_id: &str,
) -> Result<ContainerLogTarget> {
    let container_id = container_id.trim();
    if container_id.starts_with("ta-") {
        let containers = list_containers(client, environment).await?;
        let container = containers
            .into_iter()
            .find(|container| container.task_id == container_id)
            .ok_or_else(|| anyhow!("container '{}' was not found", container_id))?;
        let app = resolve_app(client, environment, &container.app_id).await?;
        return Ok(ContainerLogTarget {
            app,
            task_id: Some(container_id.to_string()),
            sandbox_id: None,
        });
    }
    if container_id.starts_with("sb-") {
        let sandboxes = list_sandboxes(client, environment, true).await?;
        let sandbox = sandboxes
            .into_iter()
            .find(|sandbox| sandbox.id == container_id)
            .ok_or_else(|| anyhow!("sandbox '{}' was not found", container_id))?;
        let app_id = sandbox
            .app_id
            .ok_or_else(|| anyhow!("sandbox '{}' has no app id", container_id))?;
        let app = resolve_app(client, environment, &app_id).await?;
        return Ok(ContainerLogTarget {
            app,
            task_id: None,
            sandbox_id: Some(container_id.to_string()),
        });
    }

    Err(anyhow!(
        "invalid container id '{}': expected prefix 'ta-' or 'sb-'",
        container_id
    ))
}

fn decode_pickle_to_json_value(bytes: &[u8]) -> Value {
    if let Ok(value) = modal_rs::pickle::decode::<Value>(bytes) {
        return value;
    }
    if let Ok(value) = modal_rs::pickle::decode::<String>(bytes) {
        return Value::String(value);
    }
    if let Ok(value) = modal_rs::pickle::decode::<bool>(bytes) {
        return Value::Bool(value);
    }
    if let Ok(value) = modal_rs::pickle::decode::<i64>(bytes) {
        return Value::Number(value.into());
    }
    if let Ok(value) = modal_rs::pickle::decode::<f64>(bytes)
        && let Some(number) = serde_json::Number::from_f64(value)
    {
        return Value::Number(number);
    }

    Value::String(format!(
        "<unprintable pickle payload ({} bytes)>",
        bytes.len()
    ))
}

#[cfg(test)]
fn output_message_text(message: String, message_bytes: Vec<u8>) -> String {
    if !message.is_empty() {
        return message;
    }
    if message_bytes.is_empty() {
        return String::new();
    }
    String::from_utf8(message_bytes)
        .unwrap_or_else(|err| String::from_utf8_lossy(err.as_bytes()).to_string())
}

async fn collect_volume_download_files(
    client: &mut ModalClient,
    volume: &modal_rs::Volume,
    remote_root: &str,
    entries: Vec<VolumeFileEntry>,
) -> Result<Vec<DownloadFile>> {
    let mut downloads = Vec::new();
    for entry in entries
        .into_iter()
        .filter(|entry| !entry.file_type.is_dir())
    {
        let bytes = client
            .volume()
            .get_file(volume, &entry.path, VolumeDownloadOptions::default())
            .await?;
        let relative = relative_remote_path(remote_root, &entry.path);
        downloads.push(DownloadFile::new(relative, bytes));
    }
    downloads.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok(downloads)
}

async fn collect_nfs_download_files(
    client: &mut ModalClient,
    nfs: &modal_rs::NetworkFileSystem,
    remote_root: &str,
    entries: Vec<modal_rs::NetworkFileSystemFileEntry>,
) -> Result<Vec<DownloadFile>> {
    let mut downloads = Vec::new();
    for entry in entries
        .into_iter()
        .filter(|entry| !entry.file_type.is_dir())
    {
        let bytes = client
            .network_file_system()
            .read_file(nfs, &entry.path)
            .await?;
        let relative = relative_remote_path(remote_root, &entry.path);
        downloads.push(DownloadFile::new(relative, bytes));
    }
    downloads.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok(downloads)
}

async fn collect_sandbox_download_files(
    filesystem: &mut SandboxFilesystem,
    remote_root: &str,
) -> Result<Vec<DownloadFile>> {
    let root = remote_root.trim();
    if root.is_empty() {
        return Err(anyhow!("remote path cannot be empty"));
    }

    let root = modal_rs::sandbox_filesystem::join_ls_entry("/", root);
    let mut downloads = Vec::new();
    let mut stack = vec![root.clone()];
    let mut visited_dirs = HashSet::new();
    visited_dirs.insert(root.clone());

    while let Some(directory) = stack.pop() {
        let entries = filesystem.ls(&directory).await?;
        for entry in entries {
            let candidate = modal_rs::sandbox_filesystem::join_ls_entry(&directory, &entry);
            if visited_dirs.contains(&candidate) {
                continue;
            }

            match filesystem.ls(&candidate).await {
                Ok(_) => {
                    visited_dirs.insert(candidate.clone());
                    stack.push(candidate);
                }
                Err(_) => {
                    let bytes = filesystem.read_file(&candidate).await?;
                    let relative = relative_remote_path(&root, &candidate);
                    downloads.push(DownloadFile::new(relative, bytes));
                }
            }
        }
    }

    downloads.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok(downloads)
}

async fn resolve_sandbox_filesystem(
    client: &mut ModalClient,
    sandbox_id: &str,
) -> Result<SandboxFilesystem> {
    let sandbox = client.sandbox().from_id(sandbox_id).await?;
    sandbox.filesystem(client).await.map_err(Into::into)
}

async fn resolve_app(
    client: &mut ModalClient,
    environment: &str,
    app_identifier: &str,
) -> Result<App> {
    if app_identifier.starts_with("ap-") {
        let apps = client
            .apps()
            .list(environment, AppListOptions::default())
            .await?;
        let app = apps
            .into_iter()
            .find(|app| app.id == app_identifier)
            .ok_or_else(|| {
                anyhow!(
                    "app '{}' was not found in '{}'",
                    app_identifier,
                    environment
                )
            })?;
        return Ok(app.app());
    }

    client
        .apps()
        .from_name(app_identifier, environment, AppOptions::default())
        .await
        .map_err(Into::into)
}

fn resolve_ssh_pubkey_sources(
    pubkey_sources: &[String],
    use_default_pubkeys: bool,
) -> Result<Vec<String>> {
    if !pubkey_sources.is_empty() {
        return Ok(pubkey_sources.to_vec());
    }
    if !use_default_pubkeys {
        return Ok(Vec::new());
    }

    default_ssh_public_key_sources()
}

fn default_ssh_public_key_sources() -> Result<Vec<String>> {
    let home = dirs::home_dir().ok_or_else(|| {
        anyhow!("could not determine HOME directory; pass `--pubkey PATH_OR_URL`")
    })?;
    let sources = default_ssh_public_key_sources_from_home(&home);
    if !sources.is_empty() {
        return Ok(sources);
    }

    let expected = DEFAULT_SSH_PUBKEY_RELATIVE_PATHS
        .iter()
        .map(|relative| home.join(relative).display().to_string())
        .collect::<Vec<_>>()
        .join(" or ");
    Err(anyhow!(
        "no SSH public key found at {expected}; pass `--pubkey PATH_OR_URL`"
    ))
}

fn default_ssh_public_key_sources_from_home(home: &Path) -> Vec<String> {
    DEFAULT_SSH_PUBKEY_RELATIVE_PATHS
        .iter()
        .map(|relative| home.join(relative))
        .filter(|path| path.is_file())
        .map(|path| path.display().to_string())
        .collect()
}

pub fn format_ssh_connection_command(ssh_info: &SandboxSshInfo) -> String {
    format_ssh_connection_command_with_options(ssh_info, &[], None)
}

pub fn format_ssh_connection_command_with_options(
    ssh_info: &SandboxSshInfo,
    send_env_keys: &[String],
    identity_file: Option<&str>,
) -> String {
    let mut args = Vec::new();
    if let Some(identity_file) = identity_file
        && !identity_file.trim().is_empty()
    {
        args.push(format!("-i {}", identity_file.trim()));
    }
    for key in normalize_send_env_keys(send_env_keys) {
        args.push(format!("-o SendEnv={key}"));
    }
    args.push(format!("root@{}", ssh_info.host));
    args.push(format!("-p {}", ssh_info.port));
    format!("ssh {}", args.join(" "))
}

fn normalize_secret_names(secret_names: &[String]) -> Vec<String> {
    let mut normalized = Vec::new();
    for raw_name in secret_names {
        let trimmed = raw_name.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !normalized
            .iter()
            .any(|existing: &String| existing == trimmed)
        {
            normalized.push(trimmed.to_string());
        }
    }
    normalized
}

fn normalize_optional_value(value: Option<&str>) -> Option<&str> {
    value.and_then(|item| {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    })
}

fn is_output_expired_error(err: &modal_rs::Error) -> bool {
    err.to_string()
        .to_ascii_lowercase()
        .contains("output expired")
}

fn normalize_send_env_keys(keys: &[String]) -> Vec<String> {
    let mut normalized = Vec::new();
    for raw_key in keys {
        let key = raw_key.trim();
        if key.is_empty() {
            continue;
        }
        if !is_valid_env_key(key) {
            continue;
        }
        if !normalized.iter().any(|existing: &String| existing == key) {
            normalized.push(key.to_string());
        }
    }
    normalized
}

fn is_valid_env_key(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first == '_' || first.is_ascii_alphabetic()) {
        return false;
    }
    chars.all(|ch| ch == '_' || ch.is_ascii_alphanumeric())
}

pub fn resolve_ssh_identity_file(identity_file: Option<&str>) -> Option<String> {
    if let Some(identity_file) = identity_file {
        let trimmed = identity_file.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }

    let home = dirs::home_dir()?;
    let path = home.join(DEFAULT_SSH_IDENTITY_FILE_RELATIVE_PATH);
    if path.is_file() {
        return Some(DEFAULT_SSH_IDENTITY_FILE_DISPLAY_PATH.to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{
        SandboxSshInfo, default_ssh_public_key_sources_from_home, format_ssh_connection_command,
        format_ssh_connection_command_with_options, is_valid_env_key, normalize_billing_resolution,
        normalize_send_env_keys, output_message_text, parse_app_rollback_version,
    };
    use serde_json::Value;
    use std::fs;

    #[test]
    fn default_ssh_public_key_sources_include_existing_default_keys() {
        let root = std::env::temp_dir().join(format!("modalrs-cli-ssh-{}", uuid::Uuid::new_v4()));
        let ssh_dir = root.join(".ssh");
        fs::create_dir_all(&ssh_dir).unwrap();

        let ed25519 = ssh_dir.join("id_ed25519.pub");
        let rsa = ssh_dir.join("id_rsa.pub");
        fs::write(&ed25519, "ssh-ed25519 AAAATESTKEY user\n").unwrap();
        fs::write(&rsa, "ssh-rsa BBBATESTKEY user\n").unwrap();

        let sources = default_ssh_public_key_sources_from_home(&root);
        assert_eq!(
            sources,
            vec![ed25519.display().to_string(), rsa.display().to_string()]
        );

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn format_ssh_connection_command_matches_cli_output_shape() {
        let command = format_ssh_connection_command(&SandboxSshInfo {
            host: "r123.modal.host".to_string(),
            port: 22000,
        });

        assert_eq!(command, "ssh root@r123.modal.host -p 22000");
    }

    #[test]
    fn format_ssh_connection_command_with_identity_and_sendenv() {
        let command = format_ssh_connection_command_with_options(
            &SandboxSshInfo {
                host: "r123.modal.host".to_string(),
                port: 22000,
            },
            &["GITHUB_TOKEN".to_string(), "GH_TOKEN".to_string()],
            Some("~/.ssh/id_ed25519"),
        );

        assert_eq!(
            command,
            "ssh -i ~/.ssh/id_ed25519 -o SendEnv=GITHUB_TOKEN -o SendEnv=GH_TOKEN root@r123.modal.host -p 22000"
        );
    }

    #[test]
    fn normalize_send_env_keys_dedupes_and_filters_invalid_keys() {
        let keys = normalize_send_env_keys(&[
            "GITHUB_TOKEN".to_string(),
            "GH_TOKEN".to_string(),
            "GH_TOKEN".to_string(),
            "1INVALID".to_string(),
            "".to_string(),
        ]);

        assert_eq!(
            keys,
            vec!["GITHUB_TOKEN".to_string(), "GH_TOKEN".to_string()]
        );
    }

    #[test]
    fn is_valid_env_key_allows_shell_compatible_names() {
        assert!(is_valid_env_key("ABC"));
        assert!(is_valid_env_key("A_1"));
        assert!(!is_valid_env_key("1A"));
        assert!(!is_valid_env_key("A-B"));
    }

    #[test]
    fn parse_app_rollback_version_accepts_default_and_v_prefix() {
        assert_eq!(parse_app_rollback_version(None).unwrap(), -1);
        assert_eq!(parse_app_rollback_version(Some("")).unwrap(), -1);
        assert_eq!(parse_app_rollback_version(Some("v3")).unwrap(), 3);
        assert_eq!(parse_app_rollback_version(Some("9")).unwrap(), 9);
    }

    #[test]
    fn parse_app_rollback_version_rejects_invalid_specifier() {
        let err = parse_app_rollback_version(Some("vx")).unwrap_err();
        assert!(err.to_string().contains("invalid version specifier"));
    }

    #[test]
    fn output_message_text_prefers_text_and_falls_back_to_bytes() {
        assert_eq!(
            output_message_text("hello".to_string(), b"world".to_vec()),
            "hello"
        );
        assert_eq!(
            output_message_text(String::new(), b"world".to_vec()),
            "world"
        );
    }

    #[test]
    fn dict_pickle_roundtrip_decodes_into_json_value() {
        let encoded = modal_rs::pickle::encode(&Value::String("value".to_string())).unwrap();
        let decoded = super::decode_pickle_to_json_value(&encoded);
        assert_eq!(decoded, Value::String("value".to_string()));
    }

    #[test]
    fn normalize_billing_resolution_defaults_to_daily() {
        assert_eq!(normalize_billing_resolution(None), "d");
        assert_eq!(normalize_billing_resolution(Some("  ")), "d");
        assert_eq!(normalize_billing_resolution(Some("h")), "h");
    }
}
