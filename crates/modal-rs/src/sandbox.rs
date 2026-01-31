//! Modal Sandbox abstraction.
//!
//! Sandboxes are isolated container environments for running code.

use crate::api::sandbox::OpenPortsOneof;
use crate::api::{
    PortSpec, PortSpecs, Sandbox as SandboxProto, SandboxCreateRequest, SandboxGetFromNameRequest,
    SandboxGetTaskIdRequest, SandboxTerminateRequest, SandboxWaitRequest,
    TaskGetCommandRouterAccessRequest, TunnelType,
};
use crate::app::App;
use crate::client::ModalClient;
use crate::error::{Error, Result};
use crate::image::Image;
use crate::secret::{Secret, merge_env_into_secrets};
use crate::task_command_router::task_command_router_client::TaskCommandRouterClient;
use crate::task_command_router::{
    TaskExecStartRequest, TaskExecStderrConfig, TaskExecStdinWriteRequest,
    TaskExecStdioFileDescriptor, TaskExecStdioReadRequest, TaskExecStdoutConfig,
    TaskExecWaitRequest,
};
use crate::volume::Volume;
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};
use tonic::codegen::InterceptedService;
use tonic::metadata::MetadataValue;
use tonic::transport::{Channel, ClientTlsConfig};
use tonic::{Request, Status};

const DEFAULT_SANDBOX_TASK_ID_TIMEOUT_SECS: f32 = 55.0;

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
    /// Volume mounts to attach to the sandbox.
    pub volume_mounts: Vec<SandboxVolumeMount>,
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
            volume_mounts: Vec::new(),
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

    /// Set the h2 ports to open in the sandbox.
    pub fn with_h2_ports(mut self, ports: Vec<u32>) -> Self {
        self.h2_ports = Some(ports);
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

/// Output handling for sandbox exec streams.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxExecOutput {
    /// Stream output back to the client.
    Pipe,
    /// Discard output.
    DevNull,
    /// Merge stderr into stdout (stderr only).
    Stdout,
}

impl Default for SandboxExecOutput {
    fn default() -> Self {
        SandboxExecOutput::Pipe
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
            task_wait_timeout_secs: DEFAULT_SANDBOX_TASK_ID_TIMEOUT_SECS,
        }
    }
}

impl SandboxExecOptions {
    /// Create options with the command to execute.
    pub fn new(command: Vec<String>) -> Self {
        Self {
            command,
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

    /// Execute a command inside this sandbox and stream stdout/stderr.
    pub async fn exec(
        &self,
        client: &mut ModalClient,
        options: SandboxExecOptions,
    ) -> Result<SandboxExecResult> {
        sandbox_exec_inner(client, self, options).await
    }

    /// Get the sandbox ID.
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

    let volume_mounts = options
        .volume_mounts
        .into_iter()
        .map(|mount| crate::api::VolumeMount {
            volume_id: mount.volume_id,
            mount_path: mount.mount_path,
            allow_background_commits: mount.allow_background_commits,
            read_only: mount.read_only,
        })
        .collect();

    let mut open_ports = Vec::new();
    if let Some(encrypted_ports) = options.encrypted_ports {
        open_ports.extend(encrypted_ports.iter().map(|port| PortSpec {
            port: *port,
            unencrypted: false,
            tunnel_type: Some(TunnelType::Unspecified as i32),
        }))
    };

    if let Some(unencrypted_ports) = options.unencrypted_ports {
        open_ports.extend(unencrypted_ports.iter().map(|port| PortSpec {
            port: *port,
            unencrypted: true,
            tunnel_type: None,
        }))
    };

    if let Some(h2_ports) = options.h2_ports {
        open_ports.extend(h2_ports.iter().map(|port| PortSpec {
            port: *port,
            unencrypted: false,
            tunnel_type: Some(TunnelType::H2 as i32),
        }))
    };

    let sandbox_definition = SandboxProto {
        image_id: image_id.to_string(),
        entrypoint_args: options.entrypoint_args,
        timeout_secs: options.timeout_secs,
        name: options.name,
        secret_ids,
        workdir: options.workdir,
        idle_timeout_secs: options.idle_timeout_secs,
        volume_mounts,
        open_ports_oneof: if open_ports.is_empty() {
            None
        } else {
            Some(OpenPortsOneof::OpenPorts(PortSpecs { ports: open_ports }))
        },
        ..Default::default()
    };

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
            pty_info: None,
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

async fn sandbox_task_id(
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

#[cfg(test)]
mod tests {
    use super::{SandboxOptions, SandboxVolumeMount, normalize_command_router_url};
    use crate::api::VolumeFsVersion;
    use crate::volume::Volume;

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
