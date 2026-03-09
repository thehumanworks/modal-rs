//! Modal Sandbox abstraction.
//!
//! Sandboxes are isolated container environments for running code.

use crate::api::pty_info::PtyType;
use crate::api::sandbox::OpenPortsOneof;
use crate::api::{
    FileDescriptor, GenericResult, GpuConfig, PortSpec, PortSpecs, PtyInfo, ResourceInfo,
    Resources, Sandbox as SandboxProto, SandboxCreateConnectTokenRequest, SandboxCreateRequest,
    SandboxGetFromNameRequest, SandboxGetLogsRequest, SandboxGetResourceUsageRequest,
    SandboxGetTaskIdRequest, SandboxGetTunnelsRequest, SandboxListRequest, SandboxRestoreRequest,
    SandboxSnapshotFsRequest, SandboxSnapshotGetRequest, SandboxSnapshotRequest,
    SandboxSnapshotWaitRequest, SandboxTag as SandboxTagProto, SandboxTagsGetRequest,
    SandboxTagsSetRequest, SandboxTerminateRequest, SandboxWaitRequest,
    SchedulerPlacement as SchedulerPlacementProto, TaskGetCommandRouterAccessRequest,
    TaskLogsBatch, TunnelType,
};
use crate::app::App;
use crate::client::ModalClient;
use crate::error::{Error, Result};
use crate::image::Image;
use crate::sandbox_filesystem::SandboxFilesystem;
use crate::secret::{Secret, merge_env_into_secrets};
use crate::task_command_router::task_command_router_client::TaskCommandRouterClient;
use crate::task_command_router::{
    TaskExecPollRequest, TaskExecPollResponse, TaskExecStartRequest, TaskExecStderrConfig,
    TaskExecStdinWriteRequest, TaskExecStdioFileDescriptor, TaskExecStdioReadRequest,
    TaskExecStdoutConfig, TaskExecWaitRequest, TaskMountDirectoryRequest,
    TaskSnapshotDirectoryRequest,
};
use crate::volume::Volume;
use reqwest::Url;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{Duration, sleep};
use tonic::codegen::InterceptedService;
use tonic::metadata::MetadataValue;
use tonic::transport::{Channel, ClientTlsConfig};
use tonic::{Request, Status, Streaming};

const DEFAULT_SANDBOX_TASK_ID_TIMEOUT_SECS: f32 = 55.0;
const DEFAULT_SSH_START_TIMEOUT_SECS: u32 = 30;
const DEFAULT_SSH_TUNNEL_TIMEOUT_SECS: f32 = 2.0;
const DEFAULT_SSH_TUNNEL_RETRIES: u32 = 5;
const DEFAULT_SSH_RETRY_BACKOFF_SECONDS: f32 = 0.5;
const DEFAULT_SSH_MAX_BACKOFF_SECONDS: f32 = 4.0;
const SSH_PORT: u32 = 22;
const SSH_PUBKEY_MAX_BYTES: usize = 1024 * 1024;
const SSH_PUBKEY_HTTP_TIMEOUT_SECS: u64 = 10;
const EXEC_STREAM_CHANNEL_CAPACITY: usize = 256;
const EXEC_WAIT_RETRY_DELAY: Duration = Duration::from_millis(250);

/// Options for creating a sandbox.
#[derive(Debug, Clone)]
pub struct SandboxOptions {
    /// Timeout in seconds (default: 300)
    pub timeout_secs: u32,
    /// Optional name for the sandbox.
    pub name: Option<String>,
    /// Entrypoint command arguments
    pub entrypoint_args: Vec<String>,
    /// Encrypted ports to open in the sandbox.
    pub encrypted_ports: Option<Vec<u32>>,
    /// Unencrypted ports (for SSH connections for example)
    pub unencrypted_ports: Option<Vec<u32>>,
    /// h2 ports to allow exposing HTTP/2 servers from the sandbox to the world
    pub h2_ports: Option<Vec<u32>>,
    /// Environment variables to set in the sandbox.
    pub env: HashMap<String, String>,
    /// Secrets to inject into the sandbox as environment variables.
    pub secrets: Vec<Secret>,
    /// Optional working directory for the sandbox.
    pub workdir: Option<String>,
    /// Optional idle timeout in seconds.
    pub idle_timeout_secs: Option<u32>,
    /// Whether checkpoint snapshots are enabled for this sandbox.
    pub enable_snapshot: bool,
    /// Volume mounts to attach to the sandbox.
    pub volume_mounts: Vec<SandboxVolumeMount>,
    /// Optional resource requests for the sandbox task.
    pub resources: Option<SandboxResources>,
    /// Optional cloud provider preference (for example `aws`).
    pub cloud_provider: Option<String>,
    /// Optional preferred regions for scheduler placement.
    pub regions: Vec<String>,
}

impl Default for SandboxOptions {
    fn default() -> Self {
        Self {
            timeout_secs: 300,
            name: None,
            entrypoint_args: vec!["sleep".to_string(), "infinity".to_string()],
            encrypted_ports: None,
            unencrypted_ports: None,
            h2_ports: None,
            env: HashMap::new(),
            secrets: Vec::new(),
            workdir: None,
            idle_timeout_secs: None,
            enable_snapshot: false,
            volume_mounts: Vec::new(),
            resources: None,
            cloud_provider: None,
            regions: Vec::new(),
        }
    }
}

impl SandboxOptions {
    /// Create options with a custom timeout.
    pub fn with_timeout(mut self, secs: u32) -> Self {
        self.timeout_secs = secs;
        self
    }

    /// Set a name for the sandbox.
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Set the entrypoint command.
    pub fn with_entrypoint(mut self, args: Vec<String>) -> Self {
        self.entrypoint_args = args;
        self
    }

    /// Set environment variables for the sandbox.
    pub fn with_env(mut self, env: HashMap<String, String>) -> Self {
        self.env = env;
        self
    }

    /// Set secrets for the sandbox.
    pub fn with_secrets(mut self, secrets: Vec<Secret>) -> Self {
        self.secrets = secrets;
        self
    }

    /// Set the working directory for the sandbox.
    pub fn with_workdir(mut self, workdir: impl Into<String>) -> Self {
        self.workdir = Some(workdir.into());
        self
    }

    /// Set the idle timeout in seconds.
    pub fn with_idle_timeout(mut self, secs: u32) -> Self {
        self.idle_timeout_secs = Some(secs);
        self
    }

    /// Enable or disable checkpoint snapshots for the sandbox.
    pub fn with_enable_snapshot(mut self, enable_snapshot: bool) -> Self {
        self.enable_snapshot = enable_snapshot;
        self
    }

    /// Set volume mounts for the sandbox.
    pub fn with_volumes(mut self, volumes: Vec<SandboxVolumeMount>) -> Self {
        self.volume_mounts = volumes;
        self
    }

    /// Attach a volume to the sandbox at the given mount path.
    pub fn with_volume(mut self, volume: &Volume, mount_path: impl Into<String>) -> Self {
        let mount =
            SandboxVolumeMount::new(volume.id(), mount_path).with_read_only(volume.is_read_only());
        self.volume_mounts.push(mount);
        self
    }

    /// Set the encrypted ports to open in the sandbox.
    pub fn with_encrypted_ports(mut self, ports: Vec<u32>) -> Self {
        self.encrypted_ports = Some(ports);
        self
    }

    /// Set the unencrypted ports to open in the sandbox.
    pub fn with_unencrypted_ports(mut self, ports: Vec<u32>) -> Self {
        self.unencrypted_ports = Some(ports);
        self
    }

    /// Ensure SSH port 22 is open as an unencrypted port.
    pub fn with_ssh_port(mut self) -> Self {
        match self.unencrypted_ports.as_mut() {
            Some(ports) => {
                if !ports.contains(&SSH_PORT) {
                    ports.push(SSH_PORT);
                }
            }
            None => {
                self.unencrypted_ports = Some(vec![SSH_PORT]);
            }
        }
        self
    }

    /// Set the h2 ports to open in the sandbox.
    pub fn with_h2_ports(mut self, ports: Vec<u32>) -> Self {
        self.h2_ports = Some(ports);
        self
    }

    /// Set sandbox resource requests.
    pub fn with_resources(mut self, resources: SandboxResources) -> Self {
        self.resources = Some(resources);
        self
    }

    /// Request memory in MiB.
    pub fn with_memory_mb(mut self, memory_mb: u32) -> Self {
        let mut resources = self.resources.unwrap_or_default();
        resources.memory_mb = Some(memory_mb);
        self.resources = Some(resources);
        self
    }

    /// Request milli CPU cores.
    pub fn with_milli_cpu(mut self, milli_cpu: u32) -> Self {
        let mut resources = self.resources.unwrap_or_default();
        resources.milli_cpu = Some(milli_cpu);
        self.resources = Some(resources);
        self
    }

    /// Request a GPU type.
    pub fn with_gpu_type(mut self, gpu_type: impl Into<String>) -> Self {
        let mut resources = self.resources.unwrap_or_default();
        resources.gpu_type = Some(gpu_type.into());
        self.resources = Some(resources);
        self
    }

    /// Set cloud provider preference.
    pub fn with_cloud_provider(mut self, cloud_provider: impl Into<String>) -> Self {
        let cloud_provider = cloud_provider.into();
        self.cloud_provider = if cloud_provider.trim().is_empty() {
            None
        } else {
            Some(cloud_provider)
        };
        self
    }

    /// Replace scheduler region preferences.
    pub fn with_regions(mut self, regions: Vec<String>) -> Self {
        self.regions = normalize_regions(regions);
        self
    }

    /// Add one scheduler region preference.
    pub fn with_region(mut self, region: impl Into<String>) -> Self {
        let region = region.into();
        if region.trim().is_empty() {
            return self;
        }
        if !self
            .regions
            .iter()
            .any(|existing| existing == region.trim())
        {
            self.regions.push(region.trim().to_string());
        }
        self
    }
}

/// Resource requests for sandbox creation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SandboxResources {
    /// Requested memory in MiB.
    pub memory_mb: Option<u32>,
    /// Requested milli CPU cores.
    pub milli_cpu: Option<u32>,
    /// Requested GPU type (for example `A100`).
    pub gpu_type: Option<String>,
}

impl SandboxResources {
    /// Request memory in MiB.
    pub fn with_memory_mb(mut self, memory_mb: u32) -> Self {
        self.memory_mb = Some(memory_mb);
        self
    }

    /// Request milli CPU cores.
    pub fn with_milli_cpu(mut self, milli_cpu: u32) -> Self {
        self.milli_cpu = Some(milli_cpu);
        self
    }

    /// Request a GPU type.
    pub fn with_gpu_type(mut self, gpu_type: impl Into<String>) -> Self {
        self.gpu_type = Some(gpu_type.into());
        self
    }
}

/// Volume mount configuration for a sandbox.
#[derive(Debug, Clone)]
pub struct SandboxVolumeMount {
    pub volume_id: String,
    pub mount_path: String,
    pub allow_background_commits: bool,
    pub read_only: bool,
}

impl SandboxVolumeMount {
    /// Create a new volume mount.
    pub fn new(volume_id: impl Into<String>, mount_path: impl Into<String>) -> Self {
        Self {
            volume_id: volume_id.into(),
            mount_path: mount_path.into(),
            // Go/JS currently hardcode `allowBackgroundCommits = true` in sandbox mounts.
            allow_background_commits: true,
            read_only: false,
        }
    }

    /// Allow background commits for the volume.
    pub fn with_allow_background_commits(mut self, allow: bool) -> Self {
        self.allow_background_commits = allow;
        self
    }

    /// Mount the volume read-only.
    pub fn with_read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }
}

/// Information about an exposed sandbox tunnel.
#[derive(Debug, Clone)]
pub struct SandboxTunnel {
    pub container_port: u32,
    pub host: String,
    pub port: u32,
    pub unencrypted_host: Option<String>,
    pub unencrypted_port: Option<u32>,
}

impl SandboxTunnel {
    /// Return the best host/port pair for a TCP connection (prefers unencrypted).
    pub fn tcp_socket(&self) -> (String, u32) {
        match (&self.unencrypted_host, self.unencrypted_port) {
            (Some(host), Some(port)) => (host.clone(), port),
            _ => (self.host.clone(), self.port),
        }
    }
}

/// Options for creating sandbox connect credentials.
#[derive(Debug, Clone, Default)]
pub struct SandboxConnectTokenOptions {
    /// Optional metadata that Modal will forward in proxy headers when connecting to the sandbox.
    pub user_metadata: Option<String>,
}

impl SandboxConnectTokenOptions {
    /// Attach user metadata to the created connect token.
    pub fn with_user_metadata(mut self, user_metadata: impl Into<String>) -> Self {
        self.user_metadata = Some(user_metadata.into());
        self
    }
}

/// URL and bearer token for connecting to a sandbox over HTTP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxConnectCredentials {
    pub url: String,
    pub token: String,
}

/// Aggregated resource usage counters for a sandbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxResourceUsage {
    pub cpu_core_nanosecs: u64,
    pub mem_gib_nanosecs: u64,
    pub gpu_nanosecs: u64,
    pub gpu_type: Option<String>,
}

/// Provisioned sandbox resource quantity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxResourceValue {
    pub value: u32,
    pub is_default: bool,
}

/// Provisioned resources attached to a sandbox listing entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxResourceInfo {
    pub memory_mb: Option<SandboxResourceValue>,
    pub milli_cpu: Option<SandboxResourceValue>,
    pub gpu_type: Option<String>,
    pub memory_mb_max: Option<u32>,
    pub ephemeral_disk_mb: Option<u32>,
    pub milli_cpu_max: Option<u32>,
}

/// Naming behavior when restoring a sandbox snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SandboxRestoreNameOverride {
    /// Preserve server-side default restore behavior.
    #[default]
    Unspecified,
    /// Restore without a sandbox name.
    None,
    /// Restore with an explicit sandbox name.
    Name(String),
}

/// Options for restoring a sandbox snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SandboxRestoreOptions {
    pub name_override: SandboxRestoreNameOverride,
}

impl SandboxRestoreOptions {
    /// Restore with an explicit sandbox name.
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name_override = SandboxRestoreNameOverride::Name(name.into());
        self
    }

    /// Restore without a sandbox name.
    pub fn without_name(mut self) -> Self {
        self.name_override = SandboxRestoreNameOverride::None;
        self
    }
}

/// Snapshot wait status derived from `GenericResult`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxSnapshotStatus {
    Unspecified,
    Success,
    Failure,
    Terminated,
    Timeout,
    InitFailure,
    InternalFailure,
    IdleTimeout,
}

impl SandboxSnapshotStatus {
    /// Returns true if the snapshot completed successfully.
    pub fn is_success(self) -> bool {
        matches!(self, SandboxSnapshotStatus::Success)
    }
}

/// Result of waiting for or polling a sandbox snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxSnapshotWaitResult {
    pub status: SandboxSnapshotStatus,
    pub exception: Option<String>,
    pub exit_code: Option<i32>,
}

impl SandboxSnapshotWaitResult {
    /// Returns true if the snapshot completed successfully.
    pub fn is_success(&self) -> bool {
        self.status.is_success()
    }
}

/// Options for starting SSH in a sandbox.
#[derive(Debug, Clone)]
pub struct SandboxSshOptions {
    /// Public keys to install into /root/.ssh/authorized_keys.
    pub pub_keys: Vec<Vec<u8>>,
    /// Environment keys to export into SSH sessions.
    pub secret_keys: Vec<String>,
    /// Timeout in seconds for starting sshd.
    pub timeout_secs: u32,
    /// Timeout in seconds for each tunnel poll.
    pub tunnel_timeout_secs: f32,
    /// Maximum retries for tunnel lookup when timing out.
    pub max_retries: u32,
    /// Initial backoff between tunnel retries.
    pub retry_backoff_seconds: f32,
    /// Maximum backoff between tunnel retries.
    pub max_backoff_seconds: f32,
}

impl Default for SandboxSshOptions {
    fn default() -> Self {
        Self {
            secret_keys: Vec::new(),
            timeout_secs: DEFAULT_SSH_START_TIMEOUT_SECS,
            tunnel_timeout_secs: DEFAULT_SSH_TUNNEL_TIMEOUT_SECS,
            max_retries: DEFAULT_SSH_TUNNEL_RETRIES,
            retry_backoff_seconds: DEFAULT_SSH_RETRY_BACKOFF_SECONDS,
            max_backoff_seconds: DEFAULT_SSH_MAX_BACKOFF_SECONDS,
            pub_keys: Vec::new(),
        }
    }
}

impl SandboxSshOptions {
    /// Replace the default SSH `AcceptEnv` keys that should be forwarded into SSH sessions.
    pub fn with_accept_env_keys(mut self, keys: Vec<String>) -> Self {
        self.secret_keys = keys;
        self
    }

    /// Replace the default secret keys.
    pub fn with_secret_keys(self, keys: Vec<String>) -> Self {
        self.with_accept_env_keys(keys)
    }

    /// Load public keys from a local path or http(s) URL.
    pub async fn with_public_key_source(mut self, pub_key_source: &str) -> Result<Self> {
        let source = pub_key_source.trim();
        if source.is_empty() {
            return Err(Error::Invalid(
                "SSH pubkey source cannot be empty".to_string(),
            ));
        }

        if source.contains("://") {
            let url = Url::parse(source).map_err(|e| {
                Error::Invalid(format!("Invalid SSH pubkey URL '{}': {}", source, e))
            })?;
            match url.scheme() {
                "http" | "https" => {
                    let bytes = fetch_pubkey_url(&url).await?;
                    self.add_pub_keys_from_bytes(&bytes, source)?;
                    return Ok(self);
                }
                "file" => {
                    let path = url.to_file_path().map_err(|_| {
                        Error::Invalid(format!("Invalid file URL for SSH pubkey: {}", source))
                    })?;
                    let bytes = read_pubkey_file(&path, source)?;
                    self.add_pub_keys_from_bytes(&bytes, source)?;
                    return Ok(self);
                }
                scheme => {
                    return Err(Error::Invalid(format!(
                        "Unsupported SSH pubkey URL scheme '{}' in '{}'",
                        scheme, source
                    )));
                }
            }
        }

        let path = expand_tilde_path(source);
        let bytes = read_pubkey_file(&path, source)?;
        self.add_pub_keys_from_bytes(&bytes, source)?;
        Ok(self)
    }

    /// Load public keys from multiple sources.
    pub async fn with_public_key_sources(mut self, pub_key_sources: &[String]) -> Result<Self> {
        let mut seen = Vec::new();
        for source in pub_key_sources {
            if seen.iter().any(|existing: &String| existing == source) {
                continue;
            }
            seen.push(source.clone());
            self = self.with_public_key_source(source).await?;
        }
        Ok(self)
    }

    /// Add a public key as raw bytes.
    pub fn with_public_key_bytes(mut self, pub_key: impl Into<Vec<u8>>) -> Self {
        let mut key = pub_key.into();
        if !key.ends_with(b"\n") {
            key.push(b'\n');
        }
        if !self.pub_keys.iter().any(|existing| existing == &key) {
            self.pub_keys.push(key);
        }
        self
    }

    fn add_pub_keys_from_bytes(&mut self, bytes: &[u8], label: &str) -> Result<()> {
        if bytes.is_empty() {
            return Err(Error::Invalid(format!(
                "SSH pubkey source '{}' is empty",
                label
            )));
        }
        if bytes.len() > SSH_PUBKEY_MAX_BYTES {
            return Err(Error::Invalid(format!(
                "SSH pubkey source '{}' exceeds {} bytes",
                label, SSH_PUBKEY_MAX_BYTES
            )));
        }
        let content = std::str::from_utf8(bytes).map_err(|_| {
            Error::Invalid(format!(
                "SSH pubkey source '{}' contains non-UTF-8 data",
                label
            ))
        })?;
        if contains_private_key_marker(content) {
            return Err(Error::Invalid(format!(
                "SSH pubkey source '{}' appears to contain a private key",
                label
            )));
        }

        let mut saw_key = false;
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            saw_key = true;
            let mut key = trimmed.as_bytes().to_vec();
            if !key.ends_with(b"\n") {
                key.push(b'\n');
            }
            if !self.pub_keys.iter().any(|existing| existing == &key) {
                self.pub_keys.push(key);
            }
        }
        if !saw_key {
            return Err(Error::Invalid(format!(
                "SSH pubkey source '{}' contained no public keys",
                label
            )));
        }
        Ok(())
    }

    /// Set the sshd start timeout in seconds.
    pub fn with_timeout(mut self, secs: u32) -> Self {
        self.timeout_secs = secs;
        self
    }

    /// Set the tunnel poll timeout in seconds.
    pub fn with_tunnel_timeout(mut self, secs: f32) -> Self {
        self.tunnel_timeout_secs = secs;
        self
    }

    /// Set the maximum number of tunnel retries.
    pub fn with_retries(mut self, retries: u32) -> Self {
        self.max_retries = retries;
        self
    }

    /// Set the initial retry backoff in seconds.
    pub fn with_retry_backoff(mut self, secs: f32) -> Self {
        self.retry_backoff_seconds = secs;
        self
    }

    /// Set the maximum retry backoff in seconds.
    pub fn with_max_backoff(mut self, secs: f32) -> Self {
        self.max_backoff_seconds = secs;
        self
    }
}

fn expand_tilde_path(path: &str) -> PathBuf {
    if path == "~"
        && let Ok(home) = std::env::var("HOME")
    {
        return PathBuf::from(home);
    }
    if let Some(stripped) = path.strip_prefix("~/")
        && let Ok(home) = std::env::var("HOME")
    {
        return PathBuf::from(home).join(stripped);
    }
    PathBuf::from(path)
}

fn read_pubkey_file(path: &Path, label: &str) -> Result<Vec<u8>> {
    if !path.exists() {
        return Err(Error::Invalid(format!(
            "SSH pubkey source '{}' does not exist. If you're running in a remote Modal environment, pass an https URL instead.",
            label
        )));
    }
    let metadata = std::fs::metadata(path).map_err(|e| {
        Error::Invalid(format!(
            "Failed to stat SSH pubkey source '{}': {}",
            label, e
        ))
    })?;
    if metadata.is_dir() {
        return Err(Error::Invalid(format!(
            "SSH pubkey source '{}' is a directory",
            label
        )));
    }
    if metadata.len() as usize > SSH_PUBKEY_MAX_BYTES {
        return Err(Error::Invalid(format!(
            "SSH pubkey source '{}' exceeds {} bytes",
            label, SSH_PUBKEY_MAX_BYTES
        )));
    }
    std::fs::read(path).map_err(|e| {
        Error::Invalid(format!(
            "Failed to read SSH pubkey source '{}': {}",
            label, e
        ))
    })
}

async fn fetch_pubkey_url(url: &Url) -> Result<Vec<u8>> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(SSH_PUBKEY_HTTP_TIMEOUT_SECS))
        .no_proxy()
        .build()
        .map_err(|e| Error::Remote(format!("Failed to build HTTP client: {}", e)))?;
    let response = client.get(url.clone()).send().await.map_err(|e| {
        Error::Remote(format!(
            "Failed to fetch SSH pubkey from URL {}: {}",
            url, e
        ))
    })?;
    let response = response.error_for_status().map_err(|e| {
        Error::Remote(format!(
            "Failed to fetch SSH pubkey from URL {}: {}",
            url, e
        ))
    })?;
    if let Some(len) = response.content_length()
        && len as usize > SSH_PUBKEY_MAX_BYTES
    {
        return Err(Error::Invalid(format!(
            "SSH pubkey URL '{}' exceeds {} bytes",
            url, SSH_PUBKEY_MAX_BYTES
        )));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|e| Error::Remote(format!("Failed to read SSH pubkey from URL {}: {}", url, e)))?;
    if bytes.len() > SSH_PUBKEY_MAX_BYTES {
        return Err(Error::Invalid(format!(
            "SSH pubkey URL '{}' exceeds {} bytes",
            url, SSH_PUBKEY_MAX_BYTES
        )));
    }
    Ok(bytes.to_vec())
}

fn contains_private_key_marker(content: &str) -> bool {
    let markers = [
        "BEGIN OPENSSH PRIVATE KEY",
        "BEGIN RSA PRIVATE KEY",
        "BEGIN DSA PRIVATE KEY",
        "BEGIN EC PRIVATE KEY",
        "BEGIN PRIVATE KEY",
    ];
    markers.iter().any(|marker| content.contains(marker))
}

/// SSH tunnel connection info.
#[derive(Debug, Clone)]
pub struct SandboxSshInfo {
    pub host: String,
    pub port: u32,
}

/// Output handling for sandbox exec streams.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SandboxExecOutput {
    /// Stream output back to the client.
    #[default]
    Pipe,
    /// Discard output.
    DevNull,
    /// Merge stderr into stdout (stderr only).
    Stdout,
}

/// PTY mode selection for sandbox exec.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxPtyType {
    Unspecified,
    Function,
    Shell,
}

impl SandboxPtyType {
    fn to_proto(self) -> PtyType {
        match self {
            SandboxPtyType::Unspecified => PtyType::Unspecified,
            SandboxPtyType::Function => PtyType::Function,
            SandboxPtyType::Shell => PtyType::Shell,
        }
    }
}

/// PTY configuration for sandbox exec.
#[derive(Debug, Clone)]
pub struct SandboxPtyInfo {
    pub winsz_rows: u32,
    pub winsz_cols: u32,
    pub env_term: Option<String>,
    pub env_colorterm: Option<String>,
    pub env_term_program: Option<String>,
    pub pty_type: SandboxPtyType,
    pub no_terminate_on_idle_stdin: bool,
}

impl SandboxPtyInfo {
    /// Create PTY settings for an interactive shell.
    pub fn shell(winsz_rows: u32, winsz_cols: u32) -> Self {
        Self {
            winsz_rows,
            winsz_cols,
            env_term: None,
            env_colorterm: None,
            env_term_program: None,
            pty_type: SandboxPtyType::Shell,
            no_terminate_on_idle_stdin: true,
        }
    }

    /// Set TERM.
    pub fn with_env_term(mut self, value: impl Into<String>) -> Self {
        self.env_term = Some(value.into());
        self
    }

    /// Set COLORTERM.
    pub fn with_env_colorterm(mut self, value: impl Into<String>) -> Self {
        self.env_colorterm = Some(value.into());
        self
    }

    /// Set TERM_PROGRAM.
    pub fn with_env_term_program(mut self, value: impl Into<String>) -> Self {
        self.env_term_program = Some(value.into());
        self
    }

    /// Set PTY type.
    pub fn with_pty_type(mut self, pty_type: SandboxPtyType) -> Self {
        self.pty_type = pty_type;
        self
    }

    /// Configure stdin idle termination.
    pub fn with_no_terminate_on_idle_stdin(mut self, enabled: bool) -> Self {
        self.no_terminate_on_idle_stdin = enabled;
        self
    }

    fn to_proto(&self) -> PtyInfo {
        PtyInfo {
            enabled: true,
            winsz_rows: self.winsz_rows,
            winsz_cols: self.winsz_cols,
            env_term: self.env_term.clone().unwrap_or_default(),
            env_colorterm: self.env_colorterm.clone().unwrap_or_default(),
            env_term_program: self.env_term_program.clone().unwrap_or_default(),
            pty_type: self.pty_type.to_proto() as i32,
            no_terminate_on_idle_stdin: self.no_terminate_on_idle_stdin,
        }
    }
}

/// Options for executing a command inside a sandbox.
#[derive(Debug, Clone)]
pub struct SandboxExecOptions {
    /// Command arguments to execute.
    pub command: Vec<String>,
    /// Timeout in seconds for the exec'd command.
    pub timeout_secs: Option<u32>,
    /// Working directory for the command.
    pub workdir: Option<String>,
    /// Stdout handling.
    pub stdout: SandboxExecOutput,
    /// Stderr handling.
    pub stderr: SandboxExecOutput,
    /// Optional stdin payload to write once.
    pub stdin: Option<Vec<u8>>,
    /// Whether to close stdin after writing.
    pub stdin_eof: bool,
    /// Optional exec ID (useful for idempotency).
    pub exec_id: Option<String>,
    /// Secrets to mount into the exec context.
    pub secrets: Vec<Secret>,
    /// Optional PTY configuration.
    pub pty_info: Option<SandboxPtyInfo>,
    /// Timeout in seconds when waiting for sandbox task readiness.
    pub task_wait_timeout_secs: f32,
}

impl Default for SandboxExecOptions {
    fn default() -> Self {
        Self {
            command: Vec::new(),
            timeout_secs: None,
            workdir: None,
            stdout: SandboxExecOutput::Pipe,
            stderr: SandboxExecOutput::Pipe,
            stdin: None,
            stdin_eof: false,
            exec_id: None,
            secrets: Vec::new(),
            pty_info: None,
            task_wait_timeout_secs: DEFAULT_SANDBOX_TASK_ID_TIMEOUT_SECS,
        }
    }
}

impl SandboxExecOptions {
    /// Create options with the command to execute.
    pub fn new(command: Vec<impl Into<String>>) -> Self {
        Self {
            command: command.into_iter().map(|s| s.into()).collect(),
            ..Default::default()
        }
    }

    /// Set the exec timeout in seconds.
    pub fn with_timeout(mut self, secs: u32) -> Self {
        self.timeout_secs = Some(secs);
        self
    }

    /// Set the sandbox task wait timeout in seconds.
    pub fn with_task_wait_timeout(mut self, secs: f32) -> Self {
        self.task_wait_timeout_secs = secs;
        self
    }

    /// Set the working directory for the command.
    pub fn with_workdir(mut self, workdir: impl Into<String>) -> Self {
        self.workdir = Some(workdir.into());
        self
    }

    /// Set stdout handling.
    pub fn with_stdout(mut self, stdout: SandboxExecOutput) -> Self {
        self.stdout = stdout;
        self
    }

    /// Set stderr handling.
    pub fn with_stderr(mut self, stderr: SandboxExecOutput) -> Self {
        self.stderr = stderr;
        self
    }

    /// Provide stdin data and close stdin after writing.
    pub fn with_stdin(mut self, data: Vec<u8>) -> Self {
        self.stdin = Some(data);
        self.stdin_eof = true;
        self
    }

    /// Configure whether to close stdin after writing.
    pub fn with_stdin_eof(mut self, eof: bool) -> Self {
        self.stdin_eof = eof;
        self
    }

    /// Set a custom exec ID.
    pub fn with_exec_id(mut self, exec_id: impl Into<String>) -> Self {
        self.exec_id = Some(exec_id.into());
        self
    }

    /// Attach secrets to the exec context.
    pub fn with_secrets(mut self, secrets: Vec<Secret>) -> Self {
        self.secrets = secrets;
        self
    }

    /// Attach PTY configuration for interactive sessions.
    pub fn with_pty_info(mut self, info: SandboxPtyInfo) -> Self {
        self.pty_info = Some(info);
        self
    }
}

/// Exit status for a sandbox exec.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxExecExitStatus {
    /// Process exited with an exit code.
    Code(i32),
    /// Process terminated due to a signal.
    Signal(i32),
}

impl SandboxExecExitStatus {
    /// Return the exit code if available.
    pub fn code(&self) -> Option<i32> {
        match self {
            SandboxExecExitStatus::Code(code) => Some(*code),
            _ => None,
        }
    }

    /// Return the terminating signal if available.
    pub fn signal(&self) -> Option<i32> {
        match self {
            SandboxExecExitStatus::Signal(signal) => Some(*signal),
            _ => None,
        }
    }

    /// Returns true when the exit status is a zero exit code.
    pub fn is_success(&self) -> bool {
        matches!(self, SandboxExecExitStatus::Code(0))
    }
}

/// Result of a sandbox exec.
#[derive(Debug, Clone)]
pub struct SandboxExecResult {
    /// Exec ID used for the command.
    pub exec_id: String,
    /// Exit status for the command.
    pub exit_status: SandboxExecExitStatus,
    /// Collected stdout bytes, if streamed.
    pub stdout: Option<Vec<u8>>,
    /// Collected stderr bytes, if streamed.
    pub stderr: Option<Vec<u8>>,
}

/// Streamed output bytes from sandbox exec.
pub type SandboxExecOutputStream = mpsc::Receiver<Result<Vec<u8>>>;

/// Live sandbox exec handle for interactive sessions.
pub struct SandboxExecStream {
    /// Exec ID used for the command.
    pub exec_id: String,
    /// Stream of stdout chunks (Ok bytes or Err on stream failure).
    stdout: Option<SandboxExecOutputStream>,
    /// Stream of stderr chunks (Ok bytes or Err on stream failure).
    stderr: Option<SandboxExecOutputStream>,
    /// Join handle that resolves when the exec exits.
    wait: Option<JoinHandle<Result<SandboxExecExitStatus>>>,
    poll_client:
        TaskCommandRouterClient<InterceptedService<Channel, TaskCommandRouterAuthInterceptor>>,
    stdin_client: Option<
        TaskCommandRouterClient<InterceptedService<Channel, TaskCommandRouterAuthInterceptor>>,
    >,
    stdin_task_id: String,
    stdin_exec_id: String,
    stdin_offset: u64,
}

impl SandboxExecStream {
    /// Take ownership of the stdout stream.
    pub fn take_stdout(&mut self) -> Option<SandboxExecOutputStream> {
        self.stdout.take()
    }

    /// Take ownership of the stderr stream.
    pub fn take_stderr(&mut self) -> Option<SandboxExecOutputStream> {
        self.stderr.take()
    }

    /// Take ownership of the wait handle.
    pub fn take_wait(&mut self) -> Option<JoinHandle<Result<SandboxExecExitStatus>>> {
        self.wait.take()
    }

    /// Create a poller for checking exec exit status without waiting.
    pub fn poller(&self) -> SandboxExecPoller {
        SandboxExecPoller {
            client: self.poll_client.clone(),
            task_id: self.stdin_task_id.clone(),
            exec_id: self.stdin_exec_id.clone(),
        }
    }

    /// Write bytes to stdin for the exec.
    pub async fn write_stdin(&mut self, data: &[u8]) -> Result<()> {
        if data.is_empty() {
            return Ok(());
        }
        let client = self
            .stdin_client
            .as_mut()
            .ok_or_else(|| Error::Invalid("stdin is already closed".to_string()))?;
        let offset = self.stdin_offset;
        self.stdin_offset += data.len() as u64;
        client
            .task_exec_stdin_write(TaskExecStdinWriteRequest {
                task_id: self.stdin_task_id.clone(),
                exec_id: self.stdin_exec_id.clone(),
                offset,
                data: data.to_vec(),
                eof: false,
            })
            .await?;
        Ok(())
    }

    /// Close stdin for the exec (sends EOF).
    pub async fn close_stdin(&mut self) -> Result<()> {
        let Some(mut client) = self.stdin_client.take() else {
            return Ok(());
        };
        let offset = self.stdin_offset;
        client
            .task_exec_stdin_write(TaskExecStdinWriteRequest {
                task_id: self.stdin_task_id.clone(),
                exec_id: self.stdin_exec_id.clone(),
                offset,
                data: Vec::new(),
                eof: true,
            })
            .await?;
        Ok(())
    }
}

/// Poller for checking exec exit status without blocking on TaskExecWait.
pub struct SandboxExecPoller {
    client: TaskCommandRouterClient<InterceptedService<Channel, TaskCommandRouterAuthInterceptor>>,
    task_id: String,
    exec_id: String,
}

impl SandboxExecPoller {
    pub async fn poll_exit(&mut self) -> Result<Option<SandboxExecExitStatus>> {
        let response = self
            .client
            .task_exec_poll(TaskExecPollRequest {
                task_id: self.task_id.clone(),
                exec_id: self.exec_id.clone(),
            })
            .await?
            .into_inner();
        Ok(map_poll_response(response))
    }
}

/// File descriptor selection for sandbox log streaming.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxLogFileDescriptor {
    Unspecified,
    Stdout,
    Stderr,
    Info,
}

impl SandboxLogFileDescriptor {
    fn to_proto(self) -> FileDescriptor {
        match self {
            SandboxLogFileDescriptor::Unspecified => FileDescriptor::Unspecified,
            SandboxLogFileDescriptor::Stdout => FileDescriptor::Stdout,
            SandboxLogFileDescriptor::Stderr => FileDescriptor::Stderr,
            SandboxLogFileDescriptor::Info => FileDescriptor::Info,
        }
    }

    fn from_proto(value: FileDescriptor) -> Self {
        match value {
            FileDescriptor::Stdout => SandboxLogFileDescriptor::Stdout,
            FileDescriptor::Stderr => SandboxLogFileDescriptor::Stderr,
            FileDescriptor::Info => SandboxLogFileDescriptor::Info,
            FileDescriptor::Unspecified => SandboxLogFileDescriptor::Unspecified,
        }
    }
}

/// Options for reading sandbox logs.
#[derive(Debug, Clone)]
pub struct SandboxLogsOptions {
    /// Which file descriptor to stream.
    pub file_descriptor: SandboxLogFileDescriptor,
    /// Timeout in seconds for log polling.
    pub timeout_secs: f32,
    /// Resume from a previous entry ID.
    pub last_entry_id: Option<String>,
}

impl Default for SandboxLogsOptions {
    fn default() -> Self {
        Self {
            file_descriptor: SandboxLogFileDescriptor::Unspecified,
            timeout_secs: 2.0,
            last_entry_id: None,
        }
    }
}

/// Single log line from sandbox logs.
#[derive(Debug, Clone)]
pub struct SandboxLogEntry {
    pub message: String,
    pub timestamp: f64,
    pub timestamp_ns: Option<u64>,
    pub file_descriptor: SandboxLogFileDescriptor,
}

/// Batch of log entries returned by SandboxGetLogs.
#[derive(Debug, Clone)]
pub struct SandboxLogsBatch {
    pub entries: Vec<SandboxLogEntry>,
    pub entry_id: Option<String>,
    pub eof: bool,
    pub app_done: bool,
}

/// Streaming logs reader for sandbox logs.
pub struct SandboxLogsStream {
    inner: Streaming<TaskLogsBatch>,
}

impl SandboxLogsStream {
    pub async fn next_batch(&mut self) -> Result<Option<SandboxLogsBatch>> {
        let Some(batch) = self.inner.message().await? else {
            return Ok(None);
        };

        let entries = batch
            .items
            .into_iter()
            .map(|item| {
                let file_descriptor = FileDescriptor::try_from(item.file_descriptor)
                    .map(SandboxLogFileDescriptor::from_proto)
                    .unwrap_or(SandboxLogFileDescriptor::Unspecified);
                SandboxLogEntry {
                    message: item.data,
                    timestamp: item.timestamp,
                    timestamp_ns: if item.timestamp_ns == 0 {
                        None
                    } else {
                        Some(item.timestamp_ns)
                    },
                    file_descriptor,
                }
            })
            .collect();

        Ok(Some(SandboxLogsBatch {
            entries,
            entry_id: if batch.entry_id.is_empty() {
                None
            } else {
                Some(batch.entry_id)
            },
            eof: batch.eof,
            app_done: batch.app_done,
        }))
    }
}

/// Streaming helper that follows sandbox logs until EOF (or until follow is disabled).
pub struct SandboxLogsFollower<'a> {
    client: &'a mut ModalClient,
    sandbox: Sandbox,
    options: SandboxLogsOptions,
    follow: bool,
    last_entry_id: Option<String>,
    reached_eof: bool,
    stream: Option<SandboxLogsStream>,
}

impl<'a> SandboxLogsFollower<'a> {
    fn new(
        client: &'a mut ModalClient,
        sandbox: &Sandbox,
        options: SandboxLogsOptions,
        follow: bool,
    ) -> Self {
        Self {
            client,
            sandbox: sandbox.clone(),
            last_entry_id: options.last_entry_id.clone(),
            options,
            follow,
            reached_eof: false,
            stream: None,
        }
    }

    pub async fn next_batch(&mut self) -> Result<Option<SandboxLogsBatch>> {
        if self.reached_eof || (!self.follow && self.stream.is_none()) {
            return Ok(None);
        }

        loop {
            if self.stream.is_none() {
                let mut options = self.options.clone();
                options.last_entry_id = self.last_entry_id.clone();
                self.stream = Some(sandbox_logs_inner(self.client, &self.sandbox, options).await?);
            }

            if let Some(batch) = self.stream.as_mut().unwrap().next_batch().await? {
                if let Some(entry_id) = &batch.entry_id {
                    self.last_entry_id = Some(entry_id.clone());
                }
                if batch.eof {
                    self.reached_eof = true;
                }
                return Ok(Some(batch));
            }

            self.stream = None;

            if self.reached_eof || !self.follow {
                return Ok(None);
            }

            sleep(Duration::from_millis(250)).await;
        }
    }
}

/// Sandbox tag for filtering list requests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxTag {
    pub name: String,
    pub value: String,
}

impl SandboxTag {
    /// Create a sandbox tag pair.
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }

    fn to_proto(&self) -> SandboxTagProto {
        SandboxTagProto {
            tag_name: self.name.clone(),
            tag_value: self.value.clone(),
        }
    }
}

/// Options for listing sandboxes.
#[derive(Debug, Clone, Default)]
pub struct SandboxListOptions {
    pub app_id: Option<String>,
    pub environment_name: Option<String>,
    pub include_finished: bool,
    pub before_timestamp: Option<f64>,
    pub tags: Vec<SandboxTag>,
}

/// Summary info for a sandbox returned by list.
#[derive(Debug, Clone)]
pub struct SandboxInfo {
    pub id: String,
    pub name: Option<String>,
    pub created_at: f64,
    pub task_info: Option<SandboxTaskInfo>,
    pub app_id: Option<String>,
    pub tags: Vec<SandboxTag>,
    pub resource_info: Option<SandboxResourceInfo>,
    pub regions: Vec<String>,
    pub image_id: Option<String>,
    pub timeout_secs: Option<u32>,
    pub idle_timeout_secs: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct SandboxTaskInfo {
    pub id: String,
    pub started_at: f64,
    pub finished_at: f64,
    pub result: Option<GenericResult>,
}

/// Result of waiting for a sandbox to finish.
#[derive(Debug, Clone)]
pub struct SandboxWaitResult {
    pub exit_code: i32,
    pub status: String,
    pub exception: Option<String>,
}

/// Represents a saved sandbox snapshot that can be waited on or restored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxSnapshot {
    id: String,
}

/// Represents a running Modal sandbox.
///
/// # Example
///
/// ```rust,no_run
/// use modal_rs::{ModalClient, AppOptions, Image, SandboxOptions};
///
/// async fn example() -> Result<(), Box<dyn std::error::Error>> {
///     let mut client = ModalClient::connect().await?;
///     let app = client.get_or_create_app("my-app", "main", AppOptions::create_if_missing()).await?;
///     let image = Image::from_id("im-xxx");
///     
///     let sandbox = client.sandboxes().create(&app, &image, SandboxOptions::default()).await?;
///     println!("Sandbox ID: {}", sandbox.id());
///     
///     sandbox.terminate(&mut client).await?;
///     Ok(())
/// }
/// ```
#[derive(Debug, Clone)]
pub struct Sandbox {
    id: String,
}

impl Sandbox {
    /// Create a new Sandbox from an ID.
    pub(crate) fn new(id: impl Into<String>) -> Self {
        Self { id: id.into() }
    }

    /// Create a new sandbox with the given app, image, and options.
    pub async fn create(
        client: &mut ModalClient,
        app: &App,
        image: &Image,
        options: SandboxOptions,
    ) -> Result<Self> {
        create_sandbox_inner(client, app, image, options).await
    }

    /// Get a running sandbox by ID.
    pub async fn from_id(client: &mut ModalClient, sandbox_id: &str) -> Result<Self> {
        sandbox_from_id_inner(client, sandbox_id).await
    }

    /// Get a running sandbox by name from a deployed app.
    pub async fn from_name(
        client: &mut ModalClient,
        app_name: &str,
        name: &str,
        environment_name: Option<&str>,
    ) -> Result<Self> {
        sandbox_from_name_inner(client, app_name, name, environment_name).await
    }

    /// Terminate this sandbox.
    pub async fn terminate(&self, client: &mut ModalClient) -> Result<()> {
        terminate_sandbox_inner(client, self).await
    }

    /// Create connect credentials for routing HTTP requests into this sandbox.
    pub async fn create_connect_token(
        &self,
        client: &mut ModalClient,
        options: SandboxConnectTokenOptions,
    ) -> Result<SandboxConnectCredentials> {
        sandbox_create_connect_token_inner(client, self, options).await
    }

    /// Fetch aggregated resource-usage counters for this sandbox.
    pub async fn resource_usage(&self, client: &mut ModalClient) -> Result<SandboxResourceUsage> {
        sandbox_resource_usage_inner(client, self).await
    }

    /// Fetch current tags for this sandbox.
    pub async fn get_tags(&self, client: &mut ModalClient) -> Result<Vec<SandboxTag>> {
        sandbox_tags_get_inner(client, self).await
    }

    /// Replace the current tags for this sandbox.
    pub async fn set_tags(&self, client: &mut ModalClient, tags: Vec<SandboxTag>) -> Result<()> {
        sandbox_tags_set_inner(client, self, tags).await
    }

    /// Create a checkpoint-style snapshot of this sandbox.
    pub async fn snapshot(&self, client: &mut ModalClient) -> Result<SandboxSnapshot> {
        sandbox_snapshot_inner(client, self).await
    }

    /// Take a filesystem snapshot of this sandbox and return the resulting image.
    pub async fn snapshot_filesystem(
        &self,
        client: &mut ModalClient,
        timeout_secs: f32,
    ) -> Result<Image> {
        sandbox_snapshot_filesystem_inner(client, self, timeout_secs).await
    }

    /// Mount an image at a directory inside the running sandbox. Pass `None` to mount an empty directory.
    pub async fn mount_directory(
        &self,
        client: &mut ModalClient,
        path: &str,
        image: Option<&Image>,
    ) -> Result<()> {
        sandbox_mount_directory_inner(client, self, path, image).await
    }

    /// Snapshot a directory inside the running sandbox into a new image.
    pub async fn snapshot_directory(&self, client: &mut ModalClient, path: &str) -> Result<Image> {
        sandbox_snapshot_directory_inner(client, self, path).await
    }

    /// Execute a command inside this sandbox and stream stdout/stderr.
    pub async fn exec(
        &self,
        client: &mut ModalClient,
        options: SandboxExecOptions,
    ) -> Result<SandboxExecResult> {
        sandbox_exec_inner(client, self, options).await
    }

    /// Execute a command inside this sandbox with live stdio streams.
    pub async fn exec_stream(
        &self,
        client: &mut ModalClient,
        options: SandboxExecOptions,
    ) -> Result<SandboxExecStream> {
        sandbox_exec_stream_inner(client, self, options).await
    }

    /// Access sandbox filesystem operations.
    pub async fn filesystem(&self, client: &mut ModalClient) -> Result<SandboxFilesystem> {
        SandboxFilesystem::new(client, self).await
    }

    /// List tunnels currently exposed for this sandbox.
    pub async fn tunnels(
        &self,
        client: &mut ModalClient,
        timeout_secs: f32,
    ) -> Result<HashMap<u32, SandboxTunnel>> {
        sandbox_tunnels_inner(client, self, timeout_secs).await
    }

    /// Prepare SSH access by installing keys and starting sshd, without waiting on tunnel info.
    pub async fn prepare_ssh_tunnel(
        &self,
        client: &mut ModalClient,
        options: SandboxSshOptions,
    ) -> Result<()> {
        sandbox_prepare_ssh_tunnel_inner(client, self, &options).await
    }

    /// Wait for SSH tunnel information (host/port) to become available.
    pub async fn get_ssh_tunnel_info(
        &self,
        client: &mut ModalClient,
        options: SandboxSshOptions,
    ) -> Result<SandboxSshInfo> {
        sandbox_get_ssh_tunnel_info_inner(client, self, &options).await
    }

    /// Start sshd in this sandbox and return SSH tunnel info.
    pub async fn start_ssh_tunnel(
        &self,
        client: &mut ModalClient,
        options: SandboxSshOptions,
    ) -> Result<SandboxSshInfo> {
        sandbox_start_ssh_tunnel_inner(client, self, options).await
    }

    /// Wait for the sandbox to finish.
    pub async fn wait(
        &self,
        client: &mut ModalClient,
        timeout_secs: Option<f32>,
    ) -> Result<SandboxWaitResult> {
        sandbox_wait_inner(client, self, timeout_secs).await
    }

    /// Poll the sandbox without waiting. Returns `None` while it is still running.
    pub async fn poll(&self, client: &mut ModalClient) -> Result<Option<SandboxWaitResult>> {
        sandbox_poll_inner(client, self).await
    }

    /// Get the sandbox ID.
    pub fn id(&self) -> &str {
        &self.id
    }
}

impl SandboxSnapshot {
    pub(crate) fn new(id: impl Into<String>) -> Self {
        Self { id: id.into() }
    }

    /// Resolve an existing sandbox snapshot by ID.
    pub async fn from_id(client: &mut ModalClient, snapshot_id: &str) -> Result<Self> {
        sandbox_snapshot_from_id_inner(client, snapshot_id).await
    }

    /// Wait for the snapshot to finish processing.
    pub async fn wait(
        &self,
        client: &mut ModalClient,
        timeout_secs: Option<f32>,
    ) -> Result<SandboxSnapshotWaitResult> {
        sandbox_snapshot_wait_inner(client, self, timeout_secs.unwrap_or_default(), false)
            .await?
            .ok_or_else(|| Error::SandboxTimeout("sandbox snapshot wait timed out".to_string()))
    }

    /// Poll the snapshot without waiting. Returns `None` while it is still processing.
    pub async fn poll(
        &self,
        client: &mut ModalClient,
    ) -> Result<Option<SandboxSnapshotWaitResult>> {
        sandbox_snapshot_wait_inner(client, self, 0.0, true).await
    }

    /// Restore a sandbox from this snapshot.
    pub async fn restore(
        &self,
        client: &mut ModalClient,
        options: SandboxRestoreOptions,
    ) -> Result<Sandbox> {
        sandbox_restore_inner(client, self, options).await
    }

    /// Get the snapshot ID.
    pub fn id(&self) -> &str {
        &self.id
    }
}

/// Namespaced sandbox operations for ModalClient.
pub struct SandboxService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> SandboxService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
    }

    /// Create a new sandbox with the given app, image, and options.
    pub async fn create(
        &mut self,
        app: &App,
        image: &Image,
        options: SandboxOptions,
    ) -> Result<Sandbox> {
        create_sandbox_inner(self.client, app, image, options).await
    }

    /// Terminate a running sandbox.
    pub async fn terminate(&mut self, sandbox: &Sandbox) -> Result<()> {
        terminate_sandbox_inner(self.client, sandbox).await
    }

    /// Create connect credentials for routing HTTP requests into a sandbox.
    pub async fn create_connect_token(
        &mut self,
        sandbox: &Sandbox,
        options: SandboxConnectTokenOptions,
    ) -> Result<SandboxConnectCredentials> {
        sandbox_create_connect_token_inner(self.client, sandbox, options).await
    }

    /// Fetch aggregated resource-usage counters for a sandbox.
    pub async fn resource_usage(&mut self, sandbox: &Sandbox) -> Result<SandboxResourceUsage> {
        sandbox_resource_usage_inner(self.client, sandbox).await
    }

    /// Fetch current tags for a sandbox.
    pub async fn get_tags(&mut self, sandbox: &Sandbox) -> Result<Vec<SandboxTag>> {
        sandbox_tags_get_inner(self.client, sandbox).await
    }

    /// Replace the current tags for a sandbox.
    pub async fn set_tags(&mut self, sandbox: &Sandbox, tags: Vec<SandboxTag>) -> Result<()> {
        sandbox_tags_set_inner(self.client, sandbox, tags).await
    }

    /// Create a checkpoint-style snapshot of a sandbox.
    pub async fn snapshot(&mut self, sandbox: &Sandbox) -> Result<SandboxSnapshot> {
        sandbox_snapshot_inner(self.client, sandbox).await
    }

    /// Resolve an existing sandbox snapshot by ID.
    pub async fn snapshot_from_id(&mut self, snapshot_id: &str) -> Result<SandboxSnapshot> {
        sandbox_snapshot_from_id_inner(self.client, snapshot_id).await
    }

    /// Wait for a sandbox snapshot to finish processing.
    pub async fn wait_snapshot(
        &mut self,
        snapshot: &SandboxSnapshot,
        timeout_secs: Option<f32>,
    ) -> Result<SandboxSnapshotWaitResult> {
        snapshot.wait(self.client, timeout_secs).await
    }

    /// Poll a sandbox snapshot without waiting.
    pub async fn poll_snapshot(
        &mut self,
        snapshot: &SandboxSnapshot,
    ) -> Result<Option<SandboxSnapshotWaitResult>> {
        snapshot.poll(self.client).await
    }

    /// Restore a sandbox from a snapshot.
    pub async fn restore_snapshot(
        &mut self,
        snapshot: &SandboxSnapshot,
        options: SandboxRestoreOptions,
    ) -> Result<Sandbox> {
        sandbox_restore_inner(self.client, snapshot, options).await
    }

    /// Take a filesystem snapshot of a sandbox and return the resulting image.
    pub async fn snapshot_filesystem(
        &mut self,
        sandbox: &Sandbox,
        timeout_secs: f32,
    ) -> Result<Image> {
        sandbox_snapshot_filesystem_inner(self.client, sandbox, timeout_secs).await
    }

    /// Mount an image at a directory inside the running sandbox. Pass `None` to mount an empty directory.
    pub async fn mount_directory(
        &mut self,
        sandbox: &Sandbox,
        path: &str,
        image: Option<&Image>,
    ) -> Result<()> {
        sandbox_mount_directory_inner(self.client, sandbox, path, image).await
    }

    /// Snapshot a directory inside the running sandbox into a new image.
    pub async fn snapshot_directory(&mut self, sandbox: &Sandbox, path: &str) -> Result<Image> {
        sandbox_snapshot_directory_inner(self.client, sandbox, path).await
    }

    /// Get a running sandbox by ID.
    pub async fn from_id(&mut self, sandbox_id: &str) -> Result<Sandbox> {
        sandbox_from_id_inner(self.client, sandbox_id).await
    }

    /// Get a running sandbox by name from a deployed app.
    pub async fn from_name(
        &mut self,
        app_name: &str,
        name: &str,
        environment_name: Option<&str>,
    ) -> Result<Sandbox> {
        sandbox_from_name_inner(self.client, app_name, name, environment_name).await
    }

    /// Execute a command inside a sandbox and stream stdout/stderr.
    pub async fn exec(
        &mut self,
        sandbox: &Sandbox,
        options: SandboxExecOptions,
    ) -> Result<SandboxExecResult> {
        sandbox_exec_inner(self.client, sandbox, options).await
    }

    /// Execute a command inside a sandbox with live stdio streams.
    pub async fn exec_stream(
        &mut self,
        sandbox: &Sandbox,
        options: SandboxExecOptions,
    ) -> Result<SandboxExecStream> {
        sandbox_exec_stream_inner(self.client, sandbox, options).await
    }

    /// List tunnels currently exposed for a sandbox.
    pub async fn tunnels(
        &mut self,
        sandbox: &Sandbox,
        timeout_secs: f32,
    ) -> Result<HashMap<u32, SandboxTunnel>> {
        sandbox_tunnels_inner(self.client, sandbox, timeout_secs).await
    }

    /// Prepare SSH access by installing keys and starting sshd, without waiting on tunnel info.
    pub async fn prepare_ssh_tunnel(
        &mut self,
        sandbox: &Sandbox,
        options: SandboxSshOptions,
    ) -> Result<()> {
        sandbox_prepare_ssh_tunnel_inner(self.client, sandbox, &options).await
    }

    /// Wait for SSH tunnel information (host/port) to become available.
    pub async fn get_ssh_tunnel_info(
        &mut self,
        sandbox: &Sandbox,
        options: SandboxSshOptions,
    ) -> Result<SandboxSshInfo> {
        sandbox_get_ssh_tunnel_info_inner(self.client, sandbox, &options).await
    }

    /// Start sshd in a sandbox and return SSH tunnel info.
    pub async fn start_ssh_tunnel(
        &mut self,
        sandbox: &Sandbox,
        options: SandboxSshOptions,
    ) -> Result<SandboxSshInfo> {
        sandbox_start_ssh_tunnel_inner(self.client, sandbox, options).await
    }

    /// List sandboxes for the given options.
    pub async fn list(&mut self, options: SandboxListOptions) -> Result<Vec<SandboxInfo>> {
        sandbox_list_inner(self.client, options).await
    }

    /// Wait for a sandbox to finish.
    pub async fn wait(
        &mut self,
        sandbox: &Sandbox,
        timeout_secs: Option<f32>,
    ) -> Result<SandboxWaitResult> {
        sandbox_wait_inner(self.client, sandbox, timeout_secs).await
    }

    /// Poll a sandbox without waiting. Returns `None` while it is still running.
    pub async fn poll(&mut self, sandbox: &Sandbox) -> Result<Option<SandboxWaitResult>> {
        sandbox_poll_inner(self.client, sandbox).await
    }

    /// Stream sandbox logs.
    pub async fn logs(
        &mut self,
        sandbox: &Sandbox,
        options: SandboxLogsOptions,
    ) -> Result<SandboxLogsStream> {
        sandbox_logs_inner(self.client, sandbox, options).await
    }

    /// Create a log follower that fetches sandbox logs until EOF (or until follow is disabled).
    pub fn logs_follow(
        &mut self,
        sandbox: &Sandbox,
        options: SandboxLogsOptions,
        follow: bool,
    ) -> SandboxLogsFollower<'_> {
        SandboxLogsFollower::new(self.client, sandbox, options, follow)
    }

    /// Access sandbox filesystem operations.
    pub async fn filesystem(&mut self, sandbox: &Sandbox) -> Result<SandboxFilesystem> {
        SandboxFilesystem::new(self.client, sandbox).await
    }
}

impl ModalClient {
    /// Access sandbox operations via a namespaced service.
    pub fn sandboxes(&mut self) -> SandboxService<'_> {
        SandboxService::new(self)
    }

    /// Access sandbox operations via a namespaced service (alias of `sandboxes`).
    pub fn sandbox(&mut self) -> SandboxService<'_> {
        SandboxService::new(self)
    }
}

async fn create_sandbox_inner(
    client: &mut ModalClient,
    app: &App,
    image: &Image,
    options: SandboxOptions,
) -> Result<Sandbox> {
    let image_id = image.id()?;
    let secrets =
        merge_env_into_secrets(client, &app.environment, &options.env, &options.secrets).await?;
    let secret_ids = secrets
        .iter()
        .map(|secret| secret.id().to_string())
        .collect();

    let sandbox_definition = sandbox_definition(image_id, secret_ids, options);

    let response = client
        .inner_mut()
        .sandbox_create(SandboxCreateRequest {
            app_id: app.id.clone(),
            definition: Some(sandbox_definition),
            environment_name: String::new(),
        })
        .await?;

    let sandbox_id = response.into_inner().sandbox_id;
    Ok(Sandbox::new(sandbox_id))
}

fn sandbox_definition(
    image_id: &str,
    secret_ids: Vec<String>,
    options: SandboxOptions,
) -> SandboxProto {
    let SandboxOptions {
        timeout_secs,
        name,
        entrypoint_args,
        encrypted_ports,
        unencrypted_ports,
        h2_ports,
        env: _,
        secrets: _,
        workdir,
        idle_timeout_secs,
        enable_snapshot,
        volume_mounts,
        resources,
        cloud_provider,
        regions,
    } = options;

    let volume_mounts = volume_mounts
        .into_iter()
        .map(|mount| crate::api::VolumeMount {
            volume_id: mount.volume_id,
            mount_path: mount.mount_path,
            allow_background_commits: mount.allow_background_commits,
            read_only: mount.read_only,
        })
        .collect();

    let mut open_ports = Vec::new();
    if let Some(encrypted_ports) = encrypted_ports {
        open_ports.extend(encrypted_ports.iter().map(|port| PortSpec {
            port: *port,
            unencrypted: false,
            tunnel_type: Some(TunnelType::Unspecified as i32),
        }));
    }

    if let Some(unencrypted_ports) = unencrypted_ports {
        open_ports.extend(unencrypted_ports.iter().map(|port| PortSpec {
            port: *port,
            unencrypted: true,
            tunnel_type: None,
        }));
    }

    if let Some(h2_ports) = h2_ports {
        open_ports.extend(h2_ports.iter().map(|port| PortSpec {
            port: *port,
            unencrypted: false,
            tunnel_type: Some(TunnelType::H2 as i32),
        }));
    }

    SandboxProto {
        image_id: image_id.to_string(),
        entrypoint_args,
        timeout_secs,
        name,
        secret_ids,
        workdir,
        idle_timeout_secs,
        enable_snapshot,
        volume_mounts,
        resources: resources.and_then(|value| sandbox_resources_to_proto(&value)),
        scheduler_placement: if regions.is_empty() {
            None
        } else {
            Some(SchedulerPlacementProto {
                regions,
                ..Default::default()
            })
        },
        cloud_provider_str: cloud_provider.unwrap_or_default(),
        open_ports_oneof: if open_ports.is_empty() {
            None
        } else {
            Some(OpenPortsOneof::OpenPorts(PortSpecs { ports: open_ports }))
        },
        ..Default::default()
    }
}

fn sandbox_resources_to_proto(resources: &SandboxResources) -> Option<Resources> {
    let memory_mb = resources
        .memory_mb
        .filter(|value| *value > 0)
        .unwrap_or_default();
    let milli_cpu = resources
        .milli_cpu
        .filter(|value| *value > 0)
        .unwrap_or_default();
    let gpu_type = resources
        .gpu_type
        .as_ref()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    if memory_mb == 0 && milli_cpu == 0 && gpu_type.is_none() {
        return None;
    }

    Some(Resources {
        memory_mb,
        milli_cpu,
        gpu_config: gpu_type.map(|gpu_type| GpuConfig {
            gpu_type,
            count: 1,
            ..Default::default()
        }),
        ..Default::default()
    })
}

fn normalize_regions(regions: Vec<String>) -> Vec<String> {
    let mut normalized = Vec::new();
    for region in regions {
        let trimmed = region.trim();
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

async fn terminate_sandbox_inner(client: &mut ModalClient, sandbox: &Sandbox) -> Result<()> {
    client
        .inner_mut()
        .sandbox_terminate(SandboxTerminateRequest {
            sandbox_id: sandbox.id().to_string(),
        })
        .await?;

    Ok(())
}

async fn sandbox_from_id_inner(client: &mut ModalClient, sandbox_id: &str) -> Result<Sandbox> {
    client
        .inner_mut()
        .sandbox_wait(SandboxWaitRequest {
            sandbox_id: sandbox_id.to_string(),
            timeout: 0.0,
        })
        .await?;

    Ok(Sandbox::new(sandbox_id))
}

async fn sandbox_create_connect_token_inner(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    options: SandboxConnectTokenOptions,
) -> Result<SandboxConnectCredentials> {
    let response = client
        .inner_mut()
        .sandbox_create_connect_token(SandboxCreateConnectTokenRequest {
            sandbox_id: sandbox.id().to_string(),
            user_metadata: options.user_metadata.unwrap_or_default(),
        })
        .await?
        .into_inner();

    Ok(SandboxConnectCredentials {
        url: response.url,
        token: response.token,
    })
}

async fn sandbox_resource_usage_inner(
    client: &mut ModalClient,
    sandbox: &Sandbox,
) -> Result<SandboxResourceUsage> {
    let response = client
        .inner_mut()
        .sandbox_get_resource_usage(SandboxGetResourceUsageRequest {
            sandbox_id: sandbox.id().to_string(),
        })
        .await?
        .into_inner();

    Ok(SandboxResourceUsage {
        cpu_core_nanosecs: response.cpu_core_nanosecs,
        mem_gib_nanosecs: response.mem_gib_nanosecs,
        gpu_nanosecs: response.gpu_nanosecs,
        gpu_type: response.gpu_type.filter(|value| !value.is_empty()),
    })
}

async fn sandbox_tags_get_inner(
    client: &mut ModalClient,
    sandbox: &Sandbox,
) -> Result<Vec<SandboxTag>> {
    let response = client
        .inner_mut()
        .sandbox_tags_get(SandboxTagsGetRequest {
            sandbox_id: sandbox.id().to_string(),
        })
        .await?
        .into_inner();

    Ok(response
        .tags
        .into_iter()
        .map(sandbox_tag_from_proto)
        .collect())
}

async fn sandbox_tags_set_inner(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    tags: Vec<SandboxTag>,
) -> Result<()> {
    let request = sandbox_tags_set_request(client.environment(), sandbox, &tags);
    client.inner_mut().sandbox_tags_set(request).await?;
    Ok(())
}

async fn sandbox_snapshot_inner(
    client: &mut ModalClient,
    sandbox: &Sandbox,
) -> Result<SandboxSnapshot> {
    let response = client
        .inner_mut()
        .sandbox_snapshot(SandboxSnapshotRequest {
            sandbox_id: sandbox.id().to_string(),
        })
        .await?
        .into_inner();

    if response.snapshot_id.is_empty() {
        return Err(Error::Remote(
            "sandbox snapshot response missing snapshot id".to_string(),
        ));
    }

    Ok(SandboxSnapshot::new(response.snapshot_id))
}

async fn sandbox_snapshot_from_id_inner(
    client: &mut ModalClient,
    snapshot_id: &str,
) -> Result<SandboxSnapshot> {
    let response = client
        .inner_mut()
        .sandbox_snapshot_get(SandboxSnapshotGetRequest {
            snapshot_id: snapshot_id.to_string(),
        })
        .await?
        .into_inner();

    if response.snapshot_id.is_empty() {
        return Err(Error::Remote(
            "sandbox snapshot lookup response missing snapshot id".to_string(),
        ));
    }

    Ok(SandboxSnapshot::new(response.snapshot_id))
}

async fn sandbox_snapshot_wait_inner(
    client: &mut ModalClient,
    snapshot: &SandboxSnapshot,
    timeout_secs: f32,
    allow_pending: bool,
) -> Result<Option<SandboxSnapshotWaitResult>> {
    let response = client
        .inner_mut()
        .sandbox_snapshot_wait(SandboxSnapshotWaitRequest {
            snapshot_id: snapshot.id().to_string(),
            timeout: timeout_secs,
        })
        .await?
        .into_inner();

    let result = response
        .result
        .ok_or_else(|| Error::Remote("sandbox snapshot wait result missing".to_string()))?;
    map_snapshot_wait_result(result, allow_pending)
}

async fn sandbox_restore_inner(
    client: &mut ModalClient,
    snapshot: &SandboxSnapshot,
    options: SandboxRestoreOptions,
) -> Result<Sandbox> {
    let response = client
        .inner_mut()
        .sandbox_restore(sandbox_restore_request(snapshot, options))
        .await?
        .into_inner();

    if response.sandbox_id.is_empty() {
        return Err(Error::Remote(
            "sandbox restore response missing sandbox id".to_string(),
        ));
    }

    Ok(Sandbox::new(response.sandbox_id))
}

async fn sandbox_snapshot_filesystem_inner(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    timeout_secs: f32,
) -> Result<Image> {
    let response = client
        .inner_mut()
        .sandbox_snapshot_fs(SandboxSnapshotFsRequest {
            sandbox_id: sandbox.id().to_string(),
            timeout: timeout_secs,
        })
        .await?
        .into_inner();

    let result = response
        .result
        .ok_or_else(|| Error::Remote("sandbox filesystem snapshot result missing".to_string()))?;
    ensure_generic_success(&result, "sandbox filesystem snapshot failed")?;

    if response.image_id.is_empty() {
        return Err(Error::Remote(
            "sandbox filesystem snapshot response missing image id".to_string(),
        ));
    }

    Ok(Image::from_id(response.image_id))
}

async fn sandbox_mount_directory_inner(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    path: &str,
    image: Option<&Image>,
) -> Result<()> {
    let path = validated_task_directory_path(path)?;
    let (task_id, mut command_router) = sandbox_command_router_client(client, sandbox).await?;
    let image_id = match image {
        Some(image) => image.id()?.to_string(),
        None => String::new(),
    };

    command_router
        .task_mount_directory(TaskMountDirectoryRequest {
            task_id,
            path: path.as_bytes().to_vec(),
            image_id,
        })
        .await?;
    Ok(())
}

async fn sandbox_snapshot_directory_inner(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    path: &str,
) -> Result<Image> {
    let path = validated_task_directory_path(path)?;
    let (task_id, mut command_router) = sandbox_command_router_client(client, sandbox).await?;
    let response = command_router
        .task_snapshot_directory(TaskSnapshotDirectoryRequest {
            task_id,
            path: path.as_bytes().to_vec(),
        })
        .await?
        .into_inner();

    if response.image_id.is_empty() {
        return Err(Error::Remote(
            "sandbox snapshot directory response missing image id".to_string(),
        ));
    }

    Ok(Image::from_id(response.image_id))
}

async fn sandbox_tunnels_inner(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    timeout_secs: f32,
) -> Result<HashMap<u32, SandboxTunnel>> {
    let response = client
        .inner_mut()
        .sandbox_get_tunnels(SandboxGetTunnelsRequest {
            sandbox_id: sandbox.id().to_string(),
            timeout: timeout_secs,
        })
        .await;

    let response = match response {
        Ok(resp) => resp.into_inner(),
        Err(status) if status.code() == tonic::Code::DeadlineExceeded => {
            return Err(Error::SandboxTimeout(
                "sandbox tunnel request timed out".to_string(),
            ));
        }
        Err(status) => return Err(Error::Status(status)),
    };

    let result = response
        .result
        .ok_or_else(|| Error::Remote("sandbox tunnel result missing".to_string()))?;
    ensure_generic_success(&result, "sandbox tunnel request failed")?;

    let mut tunnels = HashMap::new();
    for tunnel in response.tunnels {
        let unencrypted_host = tunnel.unencrypted_host.filter(|host| !host.is_empty());
        let entry = SandboxTunnel {
            container_port: tunnel.container_port,
            host: tunnel.host,
            port: tunnel.port,
            unencrypted_host,
            unencrypted_port: tunnel.unencrypted_port,
        };
        tunnels.insert(entry.container_port, entry);
    }

    Ok(tunnels)
}

async fn sandbox_start_sshd_inner(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    options: &SandboxSshOptions,
) -> Result<()> {
    let script = build_sshd_start_script(&options.secret_keys);
    let exec_options = SandboxExecOptions::new(vec!["bash".to_string(), "-lc".to_string(), script])
        .with_timeout(options.timeout_secs);
    let result = sandbox_exec_inner(client, sandbox, exec_options).await?;

    match result.exit_status {
        SandboxExecExitStatus::Code(0) => Ok(()),
        SandboxExecExitStatus::Code(code) => {
            Err(Error::Remote(format!("sshd exited with code {}", code)))
        }
        SandboxExecExitStatus::Signal(signal) => Err(Error::Remote(format!(
            "sshd terminated by signal {}",
            signal
        ))),
    }
}

async fn sandbox_write_authorized_keys_inner(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    pub_keys: &[Vec<u8>],
) -> Result<()> {
    if pub_keys.is_empty() {
        return Ok(());
    }

    let mut fs = SandboxFilesystem::new(client, sandbox).await?;
    fs.mkdir("/root/.ssh", true).await?;

    let mut file = fs.open("/root/.ssh/authorized_keys", "w").await?;
    for key in pub_keys {
        file.write(key).await?;
        if !key.ends_with(b"\n") {
            file.write(b"\n").await?;
        }
    }
    file.flush().await?;
    file.close().await?;

    let chmod_cmd = "chmod 700 /root/.ssh && chmod 600 /root/.ssh/authorized_keys";
    let exec_options = SandboxExecOptions::new(vec![
        "bash".to_string(),
        "-lc".to_string(),
        chmod_cmd.to_string(),
    ]);
    let result = sandbox_exec_inner(client, sandbox, exec_options).await?;
    match result.exit_status {
        SandboxExecExitStatus::Code(0) => Ok(()),
        SandboxExecExitStatus::Code(code) => Err(Error::Remote(format!(
            "chmod authorized_keys exited with code {}",
            code
        ))),
        SandboxExecExitStatus::Signal(signal) => Err(Error::Remote(format!(
            "chmod authorized_keys terminated by signal {}",
            signal
        ))),
    }
}

async fn sandbox_prepare_ssh_tunnel_inner(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    options: &SandboxSshOptions,
) -> Result<()> {
    sandbox_write_authorized_keys_inner(client, sandbox, &options.pub_keys).await?;
    sandbox_start_sshd_inner(client, sandbox, options).await
}

async fn sandbox_wait_for_ssh_tunnel_inner(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    options: &SandboxSshOptions,
) -> Result<SandboxSshInfo> {
    let mut attempt = 0;
    let mut backoff = options.retry_backoff_seconds;

    loop {
        match sandbox_tunnels_inner(client, sandbox, options.tunnel_timeout_secs).await {
            Ok(tunnels) => {
                if let Some(tunnel) = tunnels.get(&SSH_PORT) {
                    let (host, port) = tunnel.tcp_socket();
                    return Ok(SandboxSshInfo { host, port });
                }
                if attempt < options.max_retries {
                    sleep(Duration::from_secs_f32(backoff)).await;
                    attempt += 1;
                    backoff = (backoff * 2.0).min(options.max_backoff_seconds);
                    continue;
                }
                return Err(Error::Remote(
                    "SSH port 22 not exposed. Create the sandbox with --ssh-ready or --ssh."
                        .to_string(),
                ));
            }
            Err(Error::SandboxTimeout(_)) if attempt < options.max_retries => {
                sleep(Duration::from_secs_f32(backoff)).await;
                attempt += 1;
                backoff = (backoff * 2.0).min(options.max_backoff_seconds);
            }
            Err(err) => return Err(err),
        }
    }
}

async fn sandbox_get_ssh_tunnel_info_inner(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    options: &SandboxSshOptions,
) -> Result<SandboxSshInfo> {
    sandbox_wait_for_ssh_tunnel_inner(client, sandbox, options).await
}

async fn sandbox_start_ssh_tunnel_inner(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    options: SandboxSshOptions,
) -> Result<SandboxSshInfo> {
    sandbox_prepare_ssh_tunnel_inner(client, sandbox, &options).await?;
    sleep(Duration::from_millis(500)).await;
    sandbox_get_ssh_tunnel_info_inner(client, sandbox, &options).await
}

async fn sandbox_from_name_inner(
    client: &mut ModalClient,
    app_name: &str,
    name: &str,
    environment_name: Option<&str>,
) -> Result<Sandbox> {
    let response = client
        .inner_mut()
        .sandbox_get_from_name(SandboxGetFromNameRequest {
            sandbox_name: name.to_string(),
            environment_name: environment_name.unwrap_or_default().to_string(),
            app_name: app_name.to_string(),
        })
        .await?;

    let sandbox_id = response.into_inner().sandbox_id;
    Ok(Sandbox::new(sandbox_id))
}

async fn sandbox_list_inner(
    client: &mut ModalClient,
    options: SandboxListOptions,
) -> Result<Vec<SandboxInfo>> {
    let request = SandboxListRequest {
        app_id: options.app_id.unwrap_or_default(),
        before_timestamp: options.before_timestamp.unwrap_or_default(),
        environment_name: options.environment_name.unwrap_or_default(),
        include_finished: options.include_finished,
        tags: options.tags.iter().map(SandboxTag::to_proto).collect(),
    };

    let response = client.inner_mut().sandbox_list(request).await?.into_inner();

    Ok(response
        .sandboxes
        .into_iter()
        .map(|sandbox| SandboxInfo {
            id: sandbox.id,
            name: if sandbox.name.is_empty() {
                None
            } else {
                Some(sandbox.name)
            },
            created_at: sandbox.created_at,
            task_info: sandbox.task_info.map(|info| SandboxTaskInfo {
                id: info.id,
                started_at: info.started_at,
                finished_at: info.finished_at,
                result: info.result,
            }),
            app_id: if sandbox.app_id.is_empty() {
                None
            } else {
                Some(sandbox.app_id)
            },
            tags: sandbox
                .tags
                .into_iter()
                .map(sandbox_tag_from_proto)
                .collect(),
            resource_info: sandbox
                .resource_info
                .as_ref()
                .map(sandbox_resource_info_from_proto),
            regions: sandbox.regions,
            image_id: if sandbox.image_id.is_empty() {
                None
            } else {
                Some(sandbox.image_id)
            },
            timeout_secs: if sandbox.timeout_secs == 0 {
                None
            } else {
                Some(sandbox.timeout_secs)
            },
            idle_timeout_secs: sandbox.idle_timeout_secs,
        })
        .collect())
}

async fn sandbox_poll_inner(
    client: &mut ModalClient,
    sandbox: &Sandbox,
) -> Result<Option<SandboxWaitResult>> {
    let response = client
        .inner_mut()
        .sandbox_wait(SandboxWaitRequest {
            sandbox_id: sandbox.id().to_string(),
            timeout: 0.0,
        })
        .await?
        .into_inner();

    map_sandbox_poll_result(response.result)
}

async fn sandbox_wait_inner(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    timeout_secs: Option<f32>,
) -> Result<SandboxWaitResult> {
    let response = client
        .inner_mut()
        .sandbox_wait(SandboxWaitRequest {
            sandbox_id: sandbox.id().to_string(),
            timeout: timeout_secs.unwrap_or_default(),
        })
        .await;

    let response = match response {
        Ok(resp) => resp.into_inner(),
        Err(status) if status.code() == tonic::Code::DeadlineExceeded => {
            return Err(Error::SandboxTimeout("sandbox wait timed out".to_string()));
        }
        Err(status) => return Err(Error::Status(status)),
    };

    let result = response
        .result
        .ok_or_else(|| Error::Remote("sandbox wait result missing".to_string()))?;
    map_wait_result(result)
}

async fn sandbox_logs_inner(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    options: SandboxLogsOptions,
) -> Result<SandboxLogsStream> {
    let request = SandboxGetLogsRequest {
        sandbox_id: sandbox.id().to_string(),
        file_descriptor: options.file_descriptor.to_proto() as i32,
        timeout: options.timeout_secs,
        last_entry_id: options.last_entry_id.unwrap_or_default(),
    };

    let stream = client
        .inner_mut()
        .sandbox_get_logs(request)
        .await?
        .into_inner();
    Ok(SandboxLogsStream { inner: stream })
}

async fn sandbox_exec_inner(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    options: SandboxExecOptions,
) -> Result<SandboxExecResult> {
    let SandboxExecOptions {
        command,
        timeout_secs,
        workdir,
        stdout,
        stderr,
        stdin,
        stdin_eof,
        exec_id,
        secrets,
        pty_info,
        task_wait_timeout_secs,
    } = options;

    if command.is_empty() {
        return Err(Error::Invalid(
            "sandbox exec command args cannot be empty".to_string(),
        ));
    }

    let task_id = sandbox_task_id(client, sandbox, task_wait_timeout_secs).await?;
    let access = client
        .inner_mut()
        .task_get_command_router_access(TaskGetCommandRouterAccessRequest {
            task_id: task_id.clone(),
        })
        .await?
        .into_inner();

    if access.jwt.is_empty() || access.url.is_empty() {
        return Err(Error::Remote(
            "task command router access missing jwt or url".to_string(),
        ));
    }

    let exec_id = exec_id.unwrap_or_else(generate_exec_id);

    let mut command_router = task_command_router_client(
        &access.url,
        &access.jwt,
        client.task_command_router_insecure(),
    )
    .await?;

    let stdout_config = map_stdout_config(stdout)?;
    let stderr_config = map_stderr_config(stderr)?;

    if stderr == SandboxExecOutput::Stdout && stdout == SandboxExecOutput::DevNull {
        return Err(Error::Invalid(
            "stderr cannot be merged into stdout when stdout is DevNull".to_string(),
        ));
    }

    let secret_ids = secrets
        .iter()
        .map(|secret| secret.id().to_string())
        .collect::<Vec<String>>();

    command_router
        .task_exec_start(TaskExecStartRequest {
            task_id: task_id.clone(),
            exec_id: exec_id.clone(),
            command_args: command,
            stdout_config: stdout_config as i32,
            stderr_config: stderr_config as i32,
            timeout_secs,
            workdir,
            secret_ids,
            pty_info: pty_info.as_ref().map(SandboxPtyInfo::to_proto),
            runtime_debug: false,
        })
        .await?;

    if stdin.is_some() || stdin_eof {
        let data = stdin.unwrap_or_default();
        command_router
            .task_exec_stdin_write(TaskExecStdinWriteRequest {
                task_id: task_id.clone(),
                exec_id: exec_id.clone(),
                offset: 0,
                data,
                eof: stdin_eof,
            })
            .await?;
    }

    let collect_stdout = matches!(stdout_config, TaskExecStdoutConfig::Pipe);
    let collect_stderr = matches!(stderr_config, TaskExecStderrConfig::Pipe);

    let stdout_client = command_router.clone();
    let stdout_task_id = task_id.clone();
    let stdout_exec_id = exec_id.clone();
    let stdout_future = async move {
        if collect_stdout {
            read_exec_stream(
                stdout_client,
                stdout_task_id,
                stdout_exec_id,
                TaskExecStdioFileDescriptor::Stdout,
            )
            .await
        } else {
            Ok(Vec::new())
        }
    };

    let stderr_client = command_router.clone();
    let stderr_task_id = task_id.clone();
    let stderr_exec_id = exec_id.clone();
    let stderr_future = async move {
        if collect_stderr {
            read_exec_stream(
                stderr_client,
                stderr_task_id,
                stderr_exec_id,
                TaskExecStdioFileDescriptor::Stderr,
            )
            .await
        } else {
            Ok(Vec::new())
        }
    };

    let wait_task_id = task_id.clone();
    let wait_exec_id = exec_id.clone();
    let wait_future = async move {
        command_router
            .task_exec_wait(TaskExecWaitRequest {
                task_id: wait_task_id,
                exec_id: wait_exec_id,
            })
            .await?
            .into_inner()
            .exit_status
            .ok_or_else(|| Error::Remote("exec exited without status".to_string()))
    };

    let (stdout_bytes, stderr_bytes, exit_status) =
        tokio::try_join!(stdout_future, stderr_future, wait_future)?;

    let exit_status = match exit_status {
        crate::task_command_router::task_exec_wait_response::ExitStatus::Code(code) => {
            SandboxExecExitStatus::Code(code)
        }
        crate::task_command_router::task_exec_wait_response::ExitStatus::Signal(signal) => {
            SandboxExecExitStatus::Signal(signal)
        }
    };

    let stdout = if collect_stdout {
        Some(stdout_bytes)
    } else {
        None
    };

    let stderr = if collect_stderr {
        Some(stderr_bytes)
    } else {
        None
    };

    Ok(SandboxExecResult {
        exec_id,
        exit_status,
        stdout,
        stderr,
    })
}

async fn sandbox_exec_stream_inner(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    options: SandboxExecOptions,
) -> Result<SandboxExecStream> {
    let SandboxExecOptions {
        command,
        timeout_secs,
        workdir,
        stdout,
        stderr,
        stdin,
        stdin_eof,
        exec_id,
        secrets,
        pty_info,
        task_wait_timeout_secs,
    } = options;

    if command.is_empty() {
        return Err(Error::Invalid(
            "sandbox exec command args cannot be empty".to_string(),
        ));
    }

    let task_id = sandbox_task_id(client, sandbox, task_wait_timeout_secs).await?;
    let access = client
        .inner_mut()
        .task_get_command_router_access(TaskGetCommandRouterAccessRequest {
            task_id: task_id.clone(),
        })
        .await?
        .into_inner();

    if access.jwt.is_empty() || access.url.is_empty() {
        return Err(Error::Remote(
            "task command router access missing jwt or url".to_string(),
        ));
    }

    let exec_id = exec_id.unwrap_or_else(generate_exec_id);

    let mut command_router = task_command_router_client(
        &access.url,
        &access.jwt,
        client.task_command_router_insecure(),
    )
    .await?;

    let stdout_config = map_stdout_config(stdout)?;
    let stderr_config = map_stderr_config(stderr)?;

    if stderr == SandboxExecOutput::Stdout && stdout == SandboxExecOutput::DevNull {
        return Err(Error::Invalid(
            "stderr cannot be merged into stdout when stdout is DevNull".to_string(),
        ));
    }

    let secret_ids = secrets
        .iter()
        .map(|secret| secret.id().to_string())
        .collect::<Vec<String>>();

    command_router
        .task_exec_start(TaskExecStartRequest {
            task_id: task_id.clone(),
            exec_id: exec_id.clone(),
            command_args: command,
            stdout_config: stdout_config as i32,
            stderr_config: stderr_config as i32,
            timeout_secs,
            workdir,
            secret_ids,
            pty_info: pty_info.as_ref().map(SandboxPtyInfo::to_proto),
            runtime_debug: false,
        })
        .await?;

    let mut stdin_offset = 0u64;
    if stdin.is_some() || stdin_eof {
        let data = stdin.unwrap_or_default();
        stdin_offset = data.len() as u64;
        command_router
            .task_exec_stdin_write(TaskExecStdinWriteRequest {
                task_id: task_id.clone(),
                exec_id: exec_id.clone(),
                offset: 0,
                data,
                eof: stdin_eof,
            })
            .await?;
    }

    let collect_stdout = matches!(stdout_config, TaskExecStdoutConfig::Pipe);
    let collect_stderr = matches!(stderr_config, TaskExecStderrConfig::Pipe);

    let (stdout_tx, stdout_rx) = mpsc::channel(EXEC_STREAM_CHANNEL_CAPACITY);
    if collect_stdout {
        spawn_exec_output_forwarder(
            command_router.clone(),
            task_id.clone(),
            exec_id.clone(),
            TaskExecStdioFileDescriptor::Stdout,
            stdout_tx,
        );
    }

    let (stderr_tx, stderr_rx) = mpsc::channel(EXEC_STREAM_CHANNEL_CAPACITY);
    if collect_stderr {
        spawn_exec_output_forwarder(
            command_router.clone(),
            task_id.clone(),
            exec_id.clone(),
            TaskExecStdioFileDescriptor::Stderr,
            stderr_tx,
        );
    }

    let poll_client = command_router.clone();
    let stdin_client = if stdin_eof {
        None
    } else {
        Some(command_router.clone())
    };

    let mut wait_client = command_router.clone();
    let wait_task_id = task_id.clone();
    let wait_exec_id = exec_id.clone();
    let wait = tokio::spawn(async move {
        loop {
            let response = wait_client
                .task_exec_wait(TaskExecWaitRequest {
                    task_id: wait_task_id.clone(),
                    exec_id: wait_exec_id.clone(),
                })
                .await;

            match response {
                Ok(response) => {
                    let status = response
                        .into_inner()
                        .exit_status
                        .ok_or_else(|| Error::Remote("exec exited without status".to_string()))?;

                    let exit_status = match status {
                        crate::task_command_router::task_exec_wait_response::ExitStatus::Code(
                            code,
                        ) => SandboxExecExitStatus::Code(code),
                        crate::task_command_router::task_exec_wait_response::ExitStatus::Signal(
                            signal,
                        ) => SandboxExecExitStatus::Signal(signal),
                    };

                    return Ok(exit_status);
                }
                Err(status) if is_retryable_exec_wait_transport_error(&status) => {
                    sleep(EXEC_WAIT_RETRY_DELAY).await;
                }
                Err(status) => return Err(status.into()),
            }
        }
    });

    let stdin_exec_id = exec_id.clone();
    Ok(SandboxExecStream {
        exec_id,
        stdout: Some(stdout_rx),
        stderr: Some(stderr_rx),
        wait: Some(wait),
        poll_client,
        stdin_client,
        stdin_task_id: task_id,
        stdin_exec_id,
        stdin_offset,
    })
}

pub(crate) async fn sandbox_task_id(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    timeout_secs: f32,
) -> Result<String> {
    let response = client
        .inner_mut()
        .sandbox_get_task_id(SandboxGetTaskIdRequest {
            sandbox_id: sandbox.id().to_string(),
            timeout: Some(timeout_secs),
            wait_until_ready: true,
        })
        .await?
        .into_inner();

    if let Some(result) = response.task_result {
        return Err(Error::Remote(format!(
            "sandbox task already finished: {}",
            format_task_result(&result)
        )));
    }

    response
        .task_id
        .ok_or_else(|| Error::Remote("sandbox task id unavailable".to_string()))
}

async fn task_command_router_client(
    url: &str,
    jwt: &str,
    insecure: bool,
) -> Result<TaskCommandRouterClient<InterceptedService<Channel, TaskCommandRouterAuthInterceptor>>>
{
    let normalized = normalize_command_router_url(url, insecure);
    let mut endpoint = Channel::from_shared(normalized.clone())
        .map_err(|err| Error::Invalid(format!("invalid task command router url: {}", err)))?;
    endpoint = endpoint
        .http2_keep_alive_interval(Duration::from_secs(20))
        .keep_alive_timeout(Duration::from_secs(10))
        .keep_alive_while_idle(true);
    if normalized.starts_with("https://") {
        endpoint = endpoint.tls_config(ClientTlsConfig::new().with_native_roots())?;
    }
    let channel = endpoint.connect().await?;

    let auth_header = format!("Bearer {}", jwt);
    let interceptor = TaskCommandRouterAuthInterceptor {
        authorization: MetadataValue::try_from(auth_header)?,
    };

    Ok(TaskCommandRouterClient::with_interceptor(
        channel,
        interceptor,
    ))
}

fn normalize_command_router_url(url: &str, insecure: bool) -> String {
    let has_scheme = url.starts_with("http://") || url.starts_with("https://");
    let mut normalized = if has_scheme {
        url.to_string()
    } else if insecure {
        format!("http://{}", url)
    } else {
        format!("https://{}", url)
    };

    if insecure && normalized.starts_with("https://") {
        normalized = normalized.replacen("https://", "http://", 1);
    }

    normalized
}

fn map_stdout_config(output: SandboxExecOutput) -> Result<TaskExecStdoutConfig> {
    match output {
        SandboxExecOutput::Pipe => Ok(TaskExecStdoutConfig::Pipe),
        SandboxExecOutput::DevNull => Ok(TaskExecStdoutConfig::Devnull),
        SandboxExecOutput::Stdout => Err(Error::Invalid(
            "stdout cannot be configured as Stdout".to_string(),
        )),
    }
}

fn map_stderr_config(output: SandboxExecOutput) -> Result<TaskExecStderrConfig> {
    match output {
        SandboxExecOutput::Pipe => Ok(TaskExecStderrConfig::Pipe),
        SandboxExecOutput::DevNull => Ok(TaskExecStderrConfig::Devnull),
        SandboxExecOutput::Stdout => Ok(TaskExecStderrConfig::Stdout),
    }
}

fn spawn_exec_output_forwarder(
    mut client: TaskCommandRouterClient<
        InterceptedService<Channel, TaskCommandRouterAuthInterceptor>,
    >,
    task_id: String,
    exec_id: String,
    file_descriptor: TaskExecStdioFileDescriptor,
    sender: mpsc::Sender<Result<Vec<u8>>>,
) {
    tokio::spawn(async move {
        let response = client
            .task_exec_stdio_read(TaskExecStdioReadRequest {
                task_id,
                exec_id,
                offset: 0,
                file_descriptor: file_descriptor as i32,
            })
            .await;

        let mut stream = match response {
            Ok(resp) => resp.into_inner(),
            Err(err) => {
                let _ = sender.send(Err(err.into())).await;
                return;
            }
        };

        loop {
            match stream.message().await {
                Ok(Some(message)) => {
                    if !message.data.is_empty() && sender.send(Ok(message.data)).await.is_err() {
                        return;
                    }
                }
                Ok(None) => break,
                Err(err) => {
                    let _ = sender.send(Err(err.into())).await;
                    return;
                }
            }
        }
    });
}

async fn read_exec_stream(
    mut client: TaskCommandRouterClient<
        InterceptedService<Channel, TaskCommandRouterAuthInterceptor>,
    >,
    task_id: String,
    exec_id: String,
    file_descriptor: TaskExecStdioFileDescriptor,
) -> Result<Vec<u8>> {
    let mut stream = client
        .task_exec_stdio_read(TaskExecStdioReadRequest {
            task_id,
            exec_id,
            offset: 0,
            file_descriptor: file_descriptor as i32,
        })
        .await?
        .into_inner();

    let mut output = Vec::new();
    while let Some(message) = stream.message().await? {
        if !message.data.is_empty() {
            output.extend_from_slice(&message.data);
        }
    }
    Ok(output)
}

fn map_poll_response(response: TaskExecPollResponse) -> Option<SandboxExecExitStatus> {
    response.exit_status.map(|status| match status {
        crate::task_command_router::task_exec_poll_response::ExitStatus::Code(code) => {
            SandboxExecExitStatus::Code(code)
        }
        crate::task_command_router::task_exec_poll_response::ExitStatus::Signal(signal) => {
            SandboxExecExitStatus::Signal(signal)
        }
    })
}

fn is_retryable_exec_wait_transport_error(status: &Status) -> bool {
    let code = status.code();
    if !matches!(
        code,
        tonic::Code::Unknown
            | tonic::Code::Unavailable
            | tonic::Code::Cancelled
            | tonic::Code::DeadlineExceeded
    ) {
        return false;
    }

    let message = status.message().to_ascii_lowercase();
    message.contains("transport error")
        || message.contains("connection error")
        || message.contains("unexpected eof")
        || message.contains("stream closed")
}

fn format_task_result(result: &crate::api::GenericResult) -> String {
    let mut details = format!("{:?}", result.status());
    if !result.exception.is_empty() {
        details.push_str(&format!(": {}", result.exception));
    }
    if result.exitcode != 0 {
        details.push_str(&format!(" (exit code {})", result.exitcode));
    }
    details
}

fn ensure_generic_success(result: &crate::api::GenericResult, context: &str) -> Result<()> {
    let status = result.status();
    match status {
        crate::api::generic_result::GenericStatus::Success => Ok(()),
        crate::api::generic_result::GenericStatus::Timeout
        | crate::api::generic_result::GenericStatus::IdleTimeout => Err(Error::SandboxTimeout(
            format!("{}: {}", context, format_task_result(result)),
        )),
        _ => Err(Error::Remote(format!(
            "{}: {}",
            context,
            format_task_result(result)
        ))),
    }
}

fn build_sshd_start_script(secret_keys: &[String]) -> String {
    let mut script = String::from(
        "set -euo pipefail\n\n\
mkdir -p /run/sshd /root/.ssh /etc/ssh/sshd_config.d /etc/profile.d\n\
ssh-keygen -A >/dev/null 2>&1 || true\n\n\
if pgrep -x sshd >/dev/null; then pkill -x sshd || true; sleep 1; fi\n\n\
cat > /etc/profile.d/secrets.sh << 'PROFILE_EOF'\n\
#!/bin/bash\n\
export IS_SANDBOX=1\n\
PROFILE_EOF\n\
chmod 600 /etc/profile.d/secrets.sh\n\n",
    );

    if !secret_keys.is_empty() {
        let keys = secret_keys.join(" ");
        script.push_str(&format!(
            "# Add env vars from sandbox environment (Modal secrets)\n\
for key in {keys}; do\n\
    val=\"${{!key:-}}\"\n\
    if [ -n \"$val\" ]; then\n\
        printf 'export %s=%q\\\\n' \"$key\" \"$val\" >> /etc/profile.d/secrets.sh\n\
    fi\n\
done\n\n"
        ));
        script.push_str(&format!(
            "cat > /etc/ssh/sshd_config.d/modal_env.conf << 'SSHD_ENV_EOF'\n\
AcceptEnv {keys}\n\
SSHD_ENV_EOF\n\n"
        ));
    }

    script.push_str(
        "if [ -d /root/.ssh ]; then chmod 700 /root/.ssh; fi\n\
if [ -f /root/.ssh/authorized_keys ]; then chmod 600 /root/.ssh/authorized_keys; fi\n\n\
/usr/sbin/sshd -o PubkeyAuthentication=yes -o PasswordAuthentication=no \\\n\
    -o PermitRootLogin=prohibit-password\n",
    );

    script
}

fn map_wait_result(result: GenericResult) -> Result<SandboxWaitResult> {
    let status = result.status();
    let status_label = format!("{:?}", status);
    let exception = if result.exception.is_empty() {
        None
    } else {
        Some(result.exception.clone())
    };

    match status {
        crate::api::generic_result::GenericStatus::Timeout
        | crate::api::generic_result::GenericStatus::IdleTimeout => {
            return Err(Error::SandboxTimeout(format!(
                "sandbox wait timed out: {}",
                format_task_result(&result)
            )));
        }
        _ => {}
    }

    Ok(SandboxWaitResult {
        exit_code: result.exitcode,
        status: status_label,
        exception,
    })
}

fn map_sandbox_poll_result(result: Option<GenericResult>) -> Result<Option<SandboxWaitResult>> {
    let Some(result) = result else {
        return Ok(None);
    };

    if matches!(
        result.status(),
        crate::api::generic_result::GenericStatus::Unspecified
    ) {
        return Ok(None);
    }

    map_wait_result(result).map(Some)
}

fn sandbox_tag_from_proto(tag: SandboxTagProto) -> SandboxTag {
    SandboxTag::new(tag.tag_name, tag.tag_value)
}

fn sandbox_resource_info_from_proto(resource_info: &ResourceInfo) -> SandboxResourceInfo {
    SandboxResourceInfo {
        memory_mb: resource_info
            .memory_mb
            .as_ref()
            .map(|value| SandboxResourceValue {
                value: value.value,
                is_default: value.is_default,
            }),
        milli_cpu: resource_info
            .milli_cpu
            .as_ref()
            .map(|value| SandboxResourceValue {
                value: value.value,
                is_default: value.is_default,
            }),
        gpu_type: (!resource_info.gpu_type.is_empty()).then(|| resource_info.gpu_type.clone()),
        memory_mb_max: (resource_info.memory_mb_max != 0).then_some(resource_info.memory_mb_max),
        ephemeral_disk_mb: (resource_info.ephemeral_disk_mb != 0)
            .then_some(resource_info.ephemeral_disk_mb),
        milli_cpu_max: (resource_info.milli_cpu_max != 0).then_some(resource_info.milli_cpu_max),
    }
}

fn sandbox_tags_set_request(
    environment_name: Option<&str>,
    sandbox: &Sandbox,
    tags: &[SandboxTag],
) -> SandboxTagsSetRequest {
    SandboxTagsSetRequest {
        environment_name: environment_name.unwrap_or_default().to_string(),
        sandbox_id: sandbox.id().to_string(),
        tags: tags.iter().map(SandboxTag::to_proto).collect(),
    }
}

fn sandbox_restore_request(
    snapshot: &SandboxSnapshot,
    options: SandboxRestoreOptions,
) -> SandboxRestoreRequest {
    let (sandbox_name_override, sandbox_name_override_type) = match options.name_override {
        SandboxRestoreNameOverride::Unspecified => (
            String::new(),
            crate::api::sandbox_restore_request::SandboxNameOverrideType::Unspecified as i32,
        ),
        SandboxRestoreNameOverride::None => (
            String::new(),
            crate::api::sandbox_restore_request::SandboxNameOverrideType::None as i32,
        ),
        SandboxRestoreNameOverride::Name(name) => (
            name,
            crate::api::sandbox_restore_request::SandboxNameOverrideType::String as i32,
        ),
    };

    SandboxRestoreRequest {
        snapshot_id: snapshot.id().to_string(),
        sandbox_name_override,
        sandbox_name_override_type,
    }
}

fn map_snapshot_status(status: crate::api::generic_result::GenericStatus) -> SandboxSnapshotStatus {
    match status {
        crate::api::generic_result::GenericStatus::Unspecified => {
            SandboxSnapshotStatus::Unspecified
        }
        crate::api::generic_result::GenericStatus::Success => SandboxSnapshotStatus::Success,
        crate::api::generic_result::GenericStatus::Failure => SandboxSnapshotStatus::Failure,
        crate::api::generic_result::GenericStatus::Terminated => SandboxSnapshotStatus::Terminated,
        crate::api::generic_result::GenericStatus::Timeout => SandboxSnapshotStatus::Timeout,
        crate::api::generic_result::GenericStatus::InitFailure => {
            SandboxSnapshotStatus::InitFailure
        }
        crate::api::generic_result::GenericStatus::InternalFailure => {
            SandboxSnapshotStatus::InternalFailure
        }
        crate::api::generic_result::GenericStatus::IdleTimeout => {
            SandboxSnapshotStatus::IdleTimeout
        }
    }
}

fn map_snapshot_wait_result(
    result: GenericResult,
    allow_pending: bool,
) -> Result<Option<SandboxSnapshotWaitResult>> {
    let status = result.status();
    if allow_pending && matches!(status, crate::api::generic_result::GenericStatus::Timeout) {
        return Ok(None);
    }

    let exception = if result.exception.is_empty() {
        None
    } else {
        Some(result.exception)
    };

    Ok(Some(SandboxSnapshotWaitResult {
        status: map_snapshot_status(status),
        exception,
        exit_code: (result.exitcode != 0).then_some(result.exitcode),
    }))
}

async fn sandbox_command_router_client(
    client: &mut ModalClient,
    sandbox: &Sandbox,
) -> Result<(
    String,
    TaskCommandRouterClient<InterceptedService<Channel, TaskCommandRouterAuthInterceptor>>,
)> {
    let task_id = sandbox_task_id(client, sandbox, DEFAULT_SANDBOX_TASK_ID_TIMEOUT_SECS).await?;
    let access = client
        .inner_mut()
        .task_get_command_router_access(TaskGetCommandRouterAccessRequest {
            task_id: task_id.clone(),
        })
        .await?
        .into_inner();

    if access.jwt.is_empty() || access.url.is_empty() {
        return Err(Error::Remote(
            "task command router access missing jwt or url".to_string(),
        ));
    }

    let command_router = task_command_router_client(
        &access.url,
        &access.jwt,
        client.task_command_router_insecure(),
    )
    .await?;

    Ok((task_id, command_router))
}

fn validated_task_directory_path(path: &str) -> Result<&str> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(Error::Invalid(
            "sandbox directory path cannot be empty".to_string(),
        ));
    }
    Ok(trimmed)
}

#[cfg(test)]
mod tests {
    use super::{
        Sandbox, SandboxLogFileDescriptor, SandboxOptions, SandboxPtyInfo, SandboxPtyType,
        SandboxResources, SandboxRestoreNameOverride, SandboxRestoreOptions, SandboxSnapshot,
        SandboxSnapshotStatus, SandboxSshOptions, SandboxTag, SandboxVolumeMount,
        build_sshd_start_script, is_retryable_exec_wait_transport_error, map_poll_response,
        map_sandbox_poll_result, map_snapshot_wait_result, map_wait_result,
        normalize_command_router_url, sandbox_definition, sandbox_resource_info_from_proto,
        sandbox_restore_request, sandbox_tags_set_request, validated_task_directory_path,
    };
    use crate::api::VolumeFsVersion;
    use crate::api::pty_info::PtyType;
    use crate::api::{
        GenericResult, ResourceInfo, Sandbox as SandboxProto, SandboxTagsSetRequest,
        generic_result::GenericStatus,
    };
    use crate::error::Error;
    use crate::task_command_router::TaskExecPollResponse;
    use crate::volume::Volume;
    use std::fs;
    use std::io::Write;
    use std::time::{SystemTime, UNIX_EPOCH};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tonic::{Code, Status};

    #[test]
    fn normalize_command_router_url_defaults_to_https() {
        assert_eq!(
            normalize_command_router_url("example.com:123", false),
            "https://example.com:123"
        );
        assert_eq!(
            normalize_command_router_url("http://example.com:123", false),
            "http://example.com:123"
        );
    }

    #[test]
    fn sandbox_options_with_ssh_port_adds_port_22() {
        let options = SandboxOptions::default().with_ssh_port();
        assert_eq!(options.unencrypted_ports, Some(vec![22]));

        let options = SandboxOptions::default()
            .with_unencrypted_ports(vec![80, 443])
            .with_ssh_port();
        let ports = options.unencrypted_ports.expect("ports set");
        assert!(ports.contains(&22));
        assert!(ports.contains(&80));
        assert!(ports.contains(&443));
    }

    #[test]
    fn sandbox_definition_sets_enable_snapshot_flag() {
        let definition: SandboxProto = super::sandbox_definition(
            "im-123",
            Vec::new(),
            SandboxOptions::default().with_enable_snapshot(true),
        );
        assert!(definition.enable_snapshot);
    }

    #[test]
    fn build_sshd_start_script_includes_secret_keys() {
        let script = build_sshd_start_script(&vec!["FOO".to_string(), "BAR".to_string()]);
        assert!(script.contains("for key in FOO BAR"));
        assert!(script.contains("AcceptEnv FOO BAR"));
        assert!(script.contains("export IS_SANDBOX=1"));
        assert!(script.contains("/usr/sbin/sshd"));
    }

    #[test]
    fn build_sshd_start_script_handles_empty_keys() {
        let script = build_sshd_start_script(&Vec::new());
        assert!(!script.contains("for key in"));
        assert!(script.contains("export IS_SANDBOX=1"));
    }

    #[test]
    fn sandbox_ssh_options_accept_env_builder_sets_keys() {
        let options =
            SandboxSshOptions::default().with_accept_env_keys(vec!["FOO".into(), "BAR".into()]);
        assert_eq!(
            options.secret_keys,
            vec!["FOO".to_string(), "BAR".to_string()]
        );
    }

    #[tokio::test]
    async fn with_public_key_source_reads_local_file() {
        let mut path = std::env::temp_dir();
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        path.push(format!("modalrs_pubkey_{suffix}.pub"));

        let mut file = fs::File::create(&path).expect("create temp pubkey");
        writeln!(file, "# comment").unwrap();
        writeln!(file, "ssh-ed25519 AAAATESTKEY user").unwrap();
        writeln!(file, "ssh-rsa BBBATESTKEY user2").unwrap();
        file.flush().unwrap();
        drop(file);

        let options = SandboxSshOptions::default()
            .with_public_key_source(path.to_str().unwrap())
            .await
            .expect("load pubkeys");
        assert_eq!(options.pub_keys.len(), 2);
        assert_eq!(
            options.pub_keys[0],
            b"ssh-ed25519 AAAATESTKEY user\n".to_vec()
        );
        assert_eq!(options.pub_keys[1], b"ssh-rsa BBBATESTKEY user2\n".to_vec());

        fs::remove_file(&path).ok();
    }

    #[tokio::test]
    async fn with_public_key_source_rejects_private_key() {
        let mut path = std::env::temp_dir();
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        path.push(format!("modalrs_private_{suffix}.key"));

        fs::write(&path, "-----BEGIN OPENSSH PRIVATE KEY-----\n").unwrap();
        let err = SandboxSshOptions::default()
            .with_public_key_source(path.to_str().unwrap())
            .await
            .expect_err("should reject private key");
        assert!(matches!(err, Error::Invalid(_)));

        fs::remove_file(&path).ok();
    }

    #[tokio::test]
    async fn with_public_key_source_missing_file() {
        let mut path = std::env::temp_dir();
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        path.push(format!("modalrs_missing_{suffix}.pub"));

        let err = SandboxSshOptions::default()
            .with_public_key_source(path.to_str().unwrap())
            .await
            .expect_err("missing file should error");
        assert!(matches!(err, Error::Invalid(_)));
    }

    #[tokio::test]
    async fn with_public_key_source_http() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            if let Ok((mut stream, _)) = listener.accept().await {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf).await;
                let body = b"ssh-ed25519 CCCATESTKEY user\n";
                let response = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
                stream.write_all(response.as_bytes()).await.unwrap();
                stream.write_all(body).await.unwrap();
            }
        });

        let url = format!("http://{}/keys", addr);
        let options = SandboxSshOptions::default()
            .with_public_key_source(&url)
            .await
            .expect("load pubkeys");
        assert_eq!(options.pub_keys.len(), 1);
        assert_eq!(
            options.pub_keys[0],
            b"ssh-ed25519 CCCATESTKEY user\n".to_vec()
        );

        server.await.unwrap();
    }

    #[test]
    fn normalize_command_router_url_insecure_forces_http() {
        assert_eq!(
            normalize_command_router_url("example.com:123", true),
            "http://example.com:123"
        );
        assert_eq!(
            normalize_command_router_url("https://example.com:123", true),
            "http://example.com:123"
        );
    }

    #[test]
    fn sandbox_volume_mount_defaults_match_go_js() {
        let mount = SandboxVolumeMount::new("vo-1", "/data");
        assert!(mount.allow_background_commits);
        assert!(!mount.read_only);
    }

    #[test]
    fn with_volume_propagates_read_only_flag() {
        let volume = Volume::new("vo-1", None, None, Some(VolumeFsVersion::V2), false).read_only();
        let options = SandboxOptions::default().with_volume(&volume, "/mnt");
        assert_eq!(options.volume_mounts.len(), 1);
        assert!(options.volume_mounts[0].read_only);
        assert!(options.volume_mounts[0].allow_background_commits);
    }

    #[test]
    fn sandbox_definition_maps_resources_cloud_and_regions() {
        let options = SandboxOptions::default()
            .with_resources(
                SandboxResources::default()
                    .with_memory_mb(2048)
                    .with_milli_cpu(1500)
                    .with_gpu_type("A100"),
            )
            .with_cloud_provider("aws")
            .with_regions(vec!["us-east-1".to_string(), "eu-west-1".to_string()]);

        let definition = sandbox_definition("im-123", vec!["st-1".to_string()], options);
        let resources = definition.resources.expect("resources should be set");
        assert_eq!(resources.memory_mb, 2048);
        assert_eq!(resources.milli_cpu, 1500);
        let gpu = resources.gpu_config.expect("gpu config should be set");
        assert_eq!(gpu.gpu_type, "A100");
        assert_eq!(gpu.count, 1);
        assert_eq!(definition.cloud_provider_str, "aws");
        let placement = definition
            .scheduler_placement
            .expect("scheduler placement should be set");
        assert_eq!(placement.regions, vec!["us-east-1", "eu-west-1"]);
    }

    #[test]
    fn with_region_trims_and_dedupes() {
        let options = SandboxOptions::default()
            .with_regions(vec![
                "eu-west-1".to_string(),
                " ".to_string(),
                "eu-west-1".to_string(),
            ])
            .with_region(" us-east-1 ")
            .with_region("us-east-1");
        assert_eq!(options.regions, vec!["eu-west-1", "us-east-1"]);
    }

    #[test]
    fn sandbox_log_file_descriptor_roundtrip() {
        let value = SandboxLogFileDescriptor::Stdout;
        let proto = value.to_proto();
        let back = SandboxLogFileDescriptor::from_proto(proto);
        assert_eq!(value, back);
    }

    #[test]
    fn sandbox_pty_info_maps_fields() {
        let info = SandboxPtyInfo::shell(24, 80)
            .with_env_term("xterm-256color")
            .with_env_colorterm("truecolor")
            .with_env_term_program("Terminal")
            .with_pty_type(SandboxPtyType::Shell)
            .with_no_terminate_on_idle_stdin(false);

        let proto = info.to_proto();
        assert!(proto.enabled);
        assert_eq!(proto.winsz_rows, 24);
        assert_eq!(proto.winsz_cols, 80);
        assert_eq!(proto.env_term, "xterm-256color");
        assert_eq!(proto.env_colorterm, "truecolor");
        assert_eq!(proto.env_term_program, "Terminal");
        assert_eq!(proto.pty_type, PtyType::Shell as i32);
        assert!(!proto.no_terminate_on_idle_stdin);
    }

    #[test]
    fn poll_response_none_is_unset() {
        let response = TaskExecPollResponse { exit_status: None };
        assert!(map_poll_response(response).is_none());
    }

    #[test]
    fn poll_response_code_maps_status() {
        let response = TaskExecPollResponse {
            exit_status: Some(
                crate::task_command_router::task_exec_poll_response::ExitStatus::Code(7),
            ),
        };
        assert_eq!(
            map_poll_response(response),
            Some(super::SandboxExecExitStatus::Code(7))
        );
    }

    #[test]
    fn poll_response_signal_maps_status() {
        let response = TaskExecPollResponse {
            exit_status: Some(
                crate::task_command_router::task_exec_poll_response::ExitStatus::Signal(9),
            ),
        };
        assert_eq!(
            map_poll_response(response),
            Some(super::SandboxExecExitStatus::Signal(9))
        );
    }

    #[test]
    fn sandbox_wait_timeout_maps_to_error() {
        let result = GenericResult {
            status: GenericStatus::Timeout as i32,
            exception: "timeout".to_string(),
            ..Default::default()
        };
        let err = map_wait_result(result).unwrap_err();
        assert!(matches!(err, Error::SandboxTimeout(_)));
    }

    #[test]
    fn sandbox_poll_timeout_maps_to_terminal_error() {
        let result = GenericResult {
            status: GenericStatus::Timeout as i32,
            exception: "timeout".to_string(),
            ..Default::default()
        };

        let err = map_sandbox_poll_result(Some(result)).unwrap_err();
        assert!(matches!(err, Error::SandboxTimeout(_)));
    }

    #[test]
    fn sandbox_poll_unspecified_result_is_pending() {
        let result = GenericResult {
            status: GenericStatus::Unspecified as i32,
            ..Default::default()
        };

        assert!(
            map_sandbox_poll_result(Some(result))
                .expect("poll mapping")
                .is_none()
        );
    }

    #[test]
    fn retryable_exec_wait_transport_errors_are_classified() {
        let status = Status::new(
            Code::Unknown,
            "transport error: connection error: unexpected EOF",
        );
        assert!(is_retryable_exec_wait_transport_error(&status));
    }

    #[test]
    fn non_transport_exec_wait_errors_are_not_retryable() {
        let status = Status::new(Code::InvalidArgument, "bad request");
        assert!(!is_retryable_exec_wait_transport_error(&status));

        let status = Status::new(Code::Unknown, "remote error: exec not found");
        assert!(!is_retryable_exec_wait_transport_error(&status));
    }

    #[test]
    fn sandbox_tags_set_request_uses_environment_and_tags() {
        let sandbox = Sandbox::new("sb-123");
        let request: SandboxTagsSetRequest = sandbox_tags_set_request(
            Some("prod"),
            &sandbox,
            &[
                SandboxTag::new("team", "sdk"),
                SandboxTag::new("tier", "test"),
            ],
        );

        assert_eq!(request.environment_name, "prod");
        assert_eq!(request.sandbox_id, "sb-123");
        assert_eq!(request.tags.len(), 2);
        assert_eq!(request.tags[0].tag_name, "team");
        assert_eq!(request.tags[0].tag_value, "sdk");
    }

    #[test]
    fn sandbox_restore_request_preserves_name_override_states() {
        let snapshot = SandboxSnapshot::new("sn-123");

        let unspecified = sandbox_restore_request(&snapshot, SandboxRestoreOptions::default());
        assert_eq!(
            unspecified.sandbox_name_override_type,
            crate::api::sandbox_restore_request::SandboxNameOverrideType::Unspecified as i32
        );
        assert!(unspecified.sandbox_name_override.is_empty());

        let none =
            sandbox_restore_request(&snapshot, SandboxRestoreOptions::default().without_name());
        assert_eq!(
            none.sandbox_name_override_type,
            crate::api::sandbox_restore_request::SandboxNameOverrideType::None as i32
        );
        assert!(none.sandbox_name_override.is_empty());

        let named = sandbox_restore_request(
            &snapshot,
            SandboxRestoreOptions {
                name_override: SandboxRestoreNameOverride::Name("restored".to_string()),
            },
        );
        assert_eq!(
            named.sandbox_name_override_type,
            crate::api::sandbox_restore_request::SandboxNameOverrideType::String as i32
        );
        assert_eq!(named.sandbox_name_override, "restored");
    }

    #[test]
    fn snapshot_wait_result_treats_timeout_as_pending_when_requested() {
        let result = GenericResult {
            status: GenericStatus::Timeout as i32,
            ..Default::default()
        };

        assert!(
            map_snapshot_wait_result(result, true)
                .expect("map result")
                .is_none()
        );
    }

    #[test]
    fn snapshot_wait_result_maps_failure_status() {
        let result = GenericResult {
            status: GenericStatus::Failure as i32,
            exception: "boom".to_string(),
            exitcode: 17,
            ..Default::default()
        };

        let mapped = map_snapshot_wait_result(result, false)
            .expect("map result")
            .expect("terminal result");
        assert_eq!(mapped.status, SandboxSnapshotStatus::Failure);
        assert_eq!(mapped.exception.as_deref(), Some("boom"));
        assert_eq!(mapped.exit_code, Some(17));
        assert!(!mapped.is_success());
    }

    #[test]
    fn sandbox_resource_info_mapping_preserves_optional_values() {
        let resource_info = ResourceInfo {
            memory_mb: Some(crate::api::resource_info::ResourceValue {
                value: 4096,
                is_default: true,
            }),
            milli_cpu: Some(crate::api::resource_info::ResourceValue {
                value: 1500,
                is_default: false,
            }),
            gpu_type: "A100".to_string(),
            memory_mb_max: 8192,
            ephemeral_disk_mb: 10240,
            milli_cpu_max: 2000,
        };

        let mapped = sandbox_resource_info_from_proto(&resource_info);
        assert_eq!(
            mapped.memory_mb.as_ref().map(|value| value.value),
            Some(4096)
        );
        assert_eq!(
            mapped.memory_mb.as_ref().map(|value| value.is_default),
            Some(true)
        );
        assert_eq!(
            mapped.milli_cpu.as_ref().map(|value| value.value),
            Some(1500)
        );
        assert_eq!(mapped.gpu_type.as_deref(), Some("A100"));
        assert_eq!(mapped.memory_mb_max, Some(8192));
        assert_eq!(mapped.ephemeral_disk_mb, Some(10240));
        assert_eq!(mapped.milli_cpu_max, Some(2000));
    }

    #[test]
    fn validated_task_directory_path_rejects_blank_paths() {
        let err = validated_task_directory_path("   ").expect_err("blank path should error");
        assert!(matches!(err, Error::Invalid(_)));
        assert_eq!(
            validated_task_directory_path(" /workspace ").expect("valid path"),
            "/workspace"
        );
    }
}

#[derive(Clone)]
struct TaskCommandRouterAuthInterceptor {
    authorization: MetadataValue<tonic::metadata::Ascii>,
}

impl tonic::service::Interceptor for TaskCommandRouterAuthInterceptor {
    fn call(&mut self, mut request: Request<()>) -> std::result::Result<Request<()>, Status> {
        request
            .metadata_mut()
            .insert("authorization", self.authorization.clone());
        Ok(request)
    }
}

fn generate_exec_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("exec-{}-{}", std::process::id(), nanos)
}
