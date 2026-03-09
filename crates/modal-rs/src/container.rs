//! Modal container/task inspection and exec APIs.

use std::borrow::Cow;

use tonic::Streaming;

use crate::api::pty_info::PtyType;
use crate::api::{
    ContainerExecGetOutputRequest, ContainerExecPutInputRequest, ContainerExecRequest,
    ContainerExecWaitRequest, ContainerStopRequest, ExecOutputOption, FileDescriptor, PtyInfo,
    RuntimeInputMessage, RuntimeOutputBatch, RuntimeOutputMessage, TaskListRequest, TaskStats,
};
use crate::client::ModalClient;
use crate::error::{Error, Result};
use crate::sandbox::{Sandbox, sandbox_task_id};

const DEFAULT_SANDBOX_TASK_ID_TIMEOUT_SECS: f32 = 55.0;

/// A running container/task reported by `TaskList`.
#[derive(Debug, Clone, PartialEq)]
pub struct ContainerInfo {
    /// The task ID (`ta-...`).
    pub task_id: String,
    /// Owning app ID, when present.
    pub app_id: Option<String>,
    /// Human-readable app description, when present.
    pub app_description: Option<String>,
    /// Task start timestamp in Unix seconds, when present.
    pub started_at: Option<f64>,
}

/// Options for listing running containers/tasks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContainerListOptions {
    /// Optional environment name filter.
    pub environment_name: Option<String>,
}

impl ContainerListOptions {
    /// Set the environment name for `TaskList`.
    pub fn with_environment(mut self, environment_name: impl Into<String>) -> Self {
        self.environment_name = Some(environment_name.into());
        self
    }
}

/// Output routing for container exec stdout/stderr.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerExecOutputOption {
    Unspecified,
    DevNull,
    Pipe,
    Stdout,
    Unknown(i32),
}

impl ContainerExecOutputOption {
    fn to_proto(self) -> i32 {
        match self {
            ContainerExecOutputOption::Unspecified => ExecOutputOption::Unspecified as i32,
            ContainerExecOutputOption::DevNull => ExecOutputOption::Devnull as i32,
            ContainerExecOutputOption::Pipe => ExecOutputOption::Pipe as i32,
            ContainerExecOutputOption::Stdout => ExecOutputOption::Stdout as i32,
            ContainerExecOutputOption::Unknown(value) => value,
        }
    }
}

/// File descriptor labels attached to streamed container exec output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerExecFileDescriptor {
    Unspecified,
    Stdout,
    Stderr,
    Info,
    Unknown(i32),
}

impl ContainerExecFileDescriptor {
    fn to_proto(self) -> i32 {
        match self {
            ContainerExecFileDescriptor::Unspecified => FileDescriptor::Unspecified as i32,
            ContainerExecFileDescriptor::Stdout => FileDescriptor::Stdout as i32,
            ContainerExecFileDescriptor::Stderr => FileDescriptor::Stderr as i32,
            ContainerExecFileDescriptor::Info => FileDescriptor::Info as i32,
            ContainerExecFileDescriptor::Unknown(value) => value,
        }
    }

    fn from_proto(value: i32) -> Self {
        match FileDescriptor::try_from(value).unwrap_or(FileDescriptor::Unspecified) {
            FileDescriptor::Unspecified => ContainerExecFileDescriptor::Unspecified,
            FileDescriptor::Stdout => ContainerExecFileDescriptor::Stdout,
            FileDescriptor::Stderr => ContainerExecFileDescriptor::Stderr,
            FileDescriptor::Info => ContainerExecFileDescriptor::Info,
        }
    }
}

/// PTY type for container exec.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerPtyType {
    Unspecified,
    Function,
    Shell,
    Unknown(i32),
}

impl ContainerPtyType {
    fn to_proto(self) -> i32 {
        match self {
            ContainerPtyType::Unspecified => PtyType::Unspecified as i32,
            ContainerPtyType::Function => PtyType::Function as i32,
            ContainerPtyType::Shell => PtyType::Shell as i32,
            ContainerPtyType::Unknown(value) => value,
        }
    }
}

/// PTY settings for an interactive container exec session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerPtyInfo {
    pub winsz_rows: u32,
    pub winsz_cols: u32,
    pub env_term: Option<String>,
    pub env_colorterm: Option<String>,
    pub env_term_program: Option<String>,
    pub pty_type: ContainerPtyType,
    pub no_terminate_on_idle_stdin: bool,
}

impl ContainerPtyInfo {
    /// Build shell-style PTY settings.
    pub fn shell(winsz_rows: u32, winsz_cols: u32) -> Self {
        Self {
            winsz_rows,
            winsz_cols,
            env_term: None,
            env_colorterm: None,
            env_term_program: None,
            pty_type: ContainerPtyType::Shell,
            no_terminate_on_idle_stdin: false,
        }
    }

    /// Set `TERM`.
    pub fn with_env_term(mut self, env_term: impl Into<String>) -> Self {
        self.env_term = Some(env_term.into());
        self
    }

    /// Set `COLORTERM`.
    pub fn with_env_colorterm(mut self, env_colorterm: impl Into<String>) -> Self {
        self.env_colorterm = Some(env_colorterm.into());
        self
    }

    /// Set `TERM_PROGRAM`.
    pub fn with_env_term_program(mut self, env_term_program: impl Into<String>) -> Self {
        self.env_term_program = Some(env_term_program.into());
        self
    }

    /// Keep the process alive when stdin is idle.
    pub fn with_no_terminate_on_idle_stdin(mut self, no_terminate_on_idle_stdin: bool) -> Self {
        self.no_terminate_on_idle_stdin = no_terminate_on_idle_stdin;
        self
    }

    fn to_proto(&self) -> PtyInfo {
        PtyInfo {
            // Legacy field still expected by older runtimes when PTY is enabled.
            enabled: true,
            winsz_rows: self.winsz_rows,
            winsz_cols: self.winsz_cols,
            env_term: self.env_term.clone().unwrap_or_default(),
            env_colorterm: self.env_colorterm.clone().unwrap_or_default(),
            env_term_program: self.env_term_program.clone().unwrap_or_default(),
            pty_type: self.pty_type.to_proto(),
            no_terminate_on_idle_stdin: self.no_terminate_on_idle_stdin,
        }
    }
}

/// Options for starting a container exec session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerExecOptions {
    /// Command argv (first element is the executable).
    pub command: Vec<String>,
    /// Optional PTY settings.
    pub pty_info: Option<ContainerPtyInfo>,
    /// Internal runtime debug flag.
    pub runtime_debug: bool,
    /// stdout routing.
    pub stdout_output: ContainerExecOutputOption,
    /// stderr routing.
    pub stderr_output: ContainerExecOutputOption,
    /// Optional command timeout in seconds.
    pub timeout_secs: Option<u32>,
    /// Optional working directory.
    pub workdir: Option<String>,
    /// Secret IDs to inject.
    pub secret_ids: Vec<String>,
}

impl Default for ContainerExecOptions {
    fn default() -> Self {
        Self {
            command: Vec::new(),
            pty_info: None,
            runtime_debug: false,
            stdout_output: ContainerExecOutputOption::Pipe,
            stderr_output: ContainerExecOutputOption::Pipe,
            timeout_secs: None,
            workdir: None,
            secret_ids: Vec::new(),
        }
    }
}

impl ContainerExecOptions {
    /// Set the full command argv.
    pub fn with_command<I, S>(mut self, command: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.command = command.into_iter().map(Into::into).collect();
        self
    }

    /// Set PTY settings.
    pub fn with_pty(mut self, pty_info: ContainerPtyInfo) -> Self {
        self.pty_info = Some(pty_info);
        self
    }

    /// Set runtime debug.
    pub fn with_runtime_debug(mut self, runtime_debug: bool) -> Self {
        self.runtime_debug = runtime_debug;
        self
    }

    /// Set stdout routing.
    pub fn with_stdout_output(mut self, stdout_output: ContainerExecOutputOption) -> Self {
        self.stdout_output = stdout_output;
        self
    }

    /// Set stderr routing.
    pub fn with_stderr_output(mut self, stderr_output: ContainerExecOutputOption) -> Self {
        self.stderr_output = stderr_output;
        self
    }

    /// Set command timeout.
    pub fn with_timeout_secs(mut self, timeout_secs: u32) -> Self {
        self.timeout_secs = Some(timeout_secs);
        self
    }

    /// Set working directory.
    pub fn with_workdir(mut self, workdir: impl Into<String>) -> Self {
        self.workdir = Some(workdir.into());
        self
    }

    /// Replace secret IDs.
    pub fn with_secret_ids<I, S>(mut self, secret_ids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.secret_ids = secret_ids.into_iter().map(Into::into).collect();
        self
    }
}

/// Handle for a started container exec session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerExecSession {
    exec_id: String,
    task_id: String,
}

impl ContainerExecSession {
    pub(crate) fn new(exec_id: String, task_id: String) -> Self {
        Self { exec_id, task_id }
    }

    /// Exec session ID.
    pub fn exec_id(&self) -> &str {
        &self.exec_id
    }

    /// Task ID the session is attached to.
    pub fn task_id(&self) -> &str {
        &self.task_id
    }
}

/// Options for polling exec output.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContainerExecOutputOptions {
    pub timeout_secs: f32,
    pub last_batch_index: u64,
    pub file_descriptor: ContainerExecFileDescriptor,
    pub get_raw_bytes: bool,
}

impl Default for ContainerExecOutputOptions {
    fn default() -> Self {
        Self {
            timeout_secs: 0.0,
            last_batch_index: 0,
            file_descriptor: ContainerExecFileDescriptor::Unspecified,
            get_raw_bytes: true,
        }
    }
}

impl ContainerExecOutputOptions {
    /// Set output poll timeout.
    pub fn with_timeout_secs(mut self, timeout_secs: f32) -> Self {
        self.timeout_secs = timeout_secs;
        self
    }

    /// Set last seen batch index.
    pub fn with_last_batch_index(mut self, last_batch_index: u64) -> Self {
        self.last_batch_index = last_batch_index;
        self
    }

    /// Filter by file descriptor.
    pub fn with_file_descriptor(mut self, file_descriptor: ContainerExecFileDescriptor) -> Self {
        self.file_descriptor = file_descriptor;
        self
    }

    /// Toggle raw byte output mode.
    pub fn with_raw_bytes(mut self, get_raw_bytes: bool) -> Self {
        self.get_raw_bytes = get_raw_bytes;
        self
    }
}

/// Input payload sent to an interactive container exec session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerExecInput {
    pub message: Vec<u8>,
    pub message_index: u64,
    pub eof: bool,
}

impl ContainerExecInput {
    /// Build an input payload.
    pub fn new(message: impl Into<Vec<u8>>) -> Self {
        Self {
            message: message.into(),
            message_index: 0,
            eof: false,
        }
    }

    /// Set input message index.
    pub fn with_message_index(mut self, message_index: u64) -> Self {
        self.message_index = message_index;
        self
    }

    /// Mark stdin EOF.
    pub fn with_eof(mut self, eof: bool) -> Self {
        self.eof = eof;
        self
    }
}

/// One output message from a container exec stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerExecOutputMessage {
    pub file_descriptor: ContainerExecFileDescriptor,
    pub data: Vec<u8>,
}

impl ContainerExecOutputMessage {
    /// Decode bytes lossy as UTF-8.
    pub fn as_text_lossy(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.data)
    }
}

/// One output batch from `ContainerExecGetOutput`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerExecOutputChunk {
    pub batch_index: u64,
    pub exit_code: Option<i32>,
    pub items: Vec<ContainerExecOutputMessage>,
}

/// Wait/poll response for an exec session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContainerExecWaitResult {
    pub exit_code: Option<i32>,
    pub completed: bool,
}

/// Streaming output reader for container exec sessions.
pub struct ContainerExecOutputStream {
    inner: Streaming<RuntimeOutputBatch>,
}

impl ContainerExecOutputStream {
    /// Read the next output chunk. Returns `None` when the stream ends.
    pub async fn next_chunk(&mut self) -> Result<Option<ContainerExecOutputChunk>> {
        let Some(batch) = self.inner.message().await? else {
            return Ok(None);
        };
        Ok(Some(container_exec_output_chunk_from_proto(batch)))
    }
}

/// Namespaced container/task operations for `ModalClient`.
pub struct ContainerService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> ContainerService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
    }

    /// List running containers/tasks.
    pub async fn list(&mut self, options: ContainerListOptions) -> Result<Vec<ContainerInfo>> {
        let response = self
            .client
            .inner_mut()
            .task_list(task_list_request(options))
            .await?
            .into_inner();

        Ok(response
            .tasks
            .iter()
            .map(container_info_from_task_stats)
            .collect())
    }

    /// Start a container exec session for a task (`ta-...`) or sandbox (`sb-...`) ID.
    pub async fn exec(
        &mut self,
        container_or_sandbox_id: &str,
        options: ContainerExecOptions,
    ) -> Result<ContainerExecSession> {
        let task_id = resolve_container_target(self.client, container_or_sandbox_id).await?;
        let response = self
            .client
            .inner_mut()
            .container_exec(container_exec_request(&task_id, options)?)
            .await?
            .into_inner();

        let exec_id = required_non_empty("exec id", response.exec_id)?;
        Ok(ContainerExecSession::new(exec_id, task_id))
    }

    /// Open an output stream for a started exec session.
    pub async fn output(
        &mut self,
        session: &ContainerExecSession,
        options: ContainerExecOutputOptions,
    ) -> Result<ContainerExecOutputStream> {
        let stream = self
            .client
            .inner_mut()
            .container_exec_get_output(container_exec_get_output_request(session, options)?)
            .await?
            .into_inner();

        Ok(ContainerExecOutputStream { inner: stream })
    }

    /// Send stdin input to an interactive exec session.
    pub async fn put_input(
        &mut self,
        session: &ContainerExecSession,
        input: ContainerExecInput,
    ) -> Result<()> {
        self.client
            .inner_mut()
            .container_exec_put_input(container_exec_put_input_request(session, input)?)
            .await?;
        Ok(())
    }

    /// Wait for an exec session to complete, or poll with `timeout_secs = 0.0`.
    pub async fn wait(
        &mut self,
        session: &ContainerExecSession,
        timeout_secs: f32,
    ) -> Result<ContainerExecWaitResult> {
        let response = self
            .client
            .inner_mut()
            .container_exec_wait(container_exec_wait_request(session, timeout_secs)?)
            .await?
            .into_inner();

        Ok(ContainerExecWaitResult {
            exit_code: response.exit_code,
            completed: response.completed,
        })
    }

    /// Stop a running container/task by task (`ta-...`) or sandbox (`sb-...`) ID.
    pub async fn stop(&mut self, container_or_sandbox_id: &str) -> Result<()> {
        let task_id = resolve_container_target(self.client, container_or_sandbox_id).await?;
        self.client
            .inner_mut()
            .container_stop(ContainerStopRequest { task_id })
            .await?;
        Ok(())
    }
}

fn task_list_request(options: ContainerListOptions) -> TaskListRequest {
    TaskListRequest {
        environment_name: optional_trimmed(options.environment_name).unwrap_or_default(),
    }
}

fn container_info_from_task_stats(stats: &TaskStats) -> ContainerInfo {
    ContainerInfo {
        task_id: stats.task_id.clone(),
        app_id: optional_trimmed(Some(stats.app_id.clone())),
        app_description: optional_trimmed(Some(stats.app_description.clone())),
        started_at: if stats.started_at > 0.0 {
            Some(stats.started_at)
        } else {
            None
        },
    }
}

fn container_exec_request(
    task_id: &str,
    options: ContainerExecOptions,
) -> Result<ContainerExecRequest> {
    let command = validate_exec_command(options.command)?;
    let workdir = optional_trimmed(options.workdir).unwrap_or_default();
    let secret_ids = options
        .secret_ids
        .into_iter()
        .filter_map(|secret_id| optional_trimmed(Some(secret_id)))
        .collect();

    Ok(ContainerExecRequest {
        task_id: required_non_empty("task id", task_id.to_string())?,
        command,
        pty_info: options.pty_info.map(|pty| pty.to_proto()),
        runtime_debug: options.runtime_debug,
        stdout_output: options.stdout_output.to_proto(),
        stderr_output: options.stderr_output.to_proto(),
        timeout_secs: options.timeout_secs.unwrap_or_default(),
        workdir: if workdir.is_empty() {
            None
        } else {
            Some(workdir)
        },
        secret_ids,
        ..Default::default()
    })
}

fn container_exec_get_output_request(
    session: &ContainerExecSession,
    options: ContainerExecOutputOptions,
) -> Result<ContainerExecGetOutputRequest> {
    if options.timeout_secs < 0.0 {
        return Err(Error::Invalid(
            "container exec output timeout cannot be negative".to_string(),
        ));
    }

    Ok(ContainerExecGetOutputRequest {
        exec_id: required_non_empty("exec id", session.exec_id.clone())?,
        timeout: options.timeout_secs,
        last_batch_index: options.last_batch_index,
        file_descriptor: options.file_descriptor.to_proto(),
        get_raw_bytes: options.get_raw_bytes,
    })
}

fn container_exec_put_input_request(
    session: &ContainerExecSession,
    input: ContainerExecInput,
) -> Result<ContainerExecPutInputRequest> {
    Ok(ContainerExecPutInputRequest {
        exec_id: required_non_empty("exec id", session.exec_id.clone())?,
        input: Some(RuntimeInputMessage {
            message: input.message,
            message_index: input.message_index,
            eof: input.eof,
        }),
    })
}

fn container_exec_wait_request(
    session: &ContainerExecSession,
    timeout_secs: f32,
) -> Result<ContainerExecWaitRequest> {
    if timeout_secs < 0.0 {
        return Err(Error::Invalid(
            "container exec wait timeout cannot be negative".to_string(),
        ));
    }

    Ok(ContainerExecWaitRequest {
        exec_id: required_non_empty("exec id", session.exec_id.clone())?,
        timeout: timeout_secs,
    })
}

async fn resolve_container_target(
    client: &mut ModalClient,
    container_or_sandbox_id: &str,
) -> Result<String> {
    let target_id = validate_container_target_id(container_or_sandbox_id)?;

    if target_id.starts_with("ta-") {
        return Ok(target_id.to_string());
    }

    let sandbox = Sandbox::new(target_id);
    sandbox_task_id(client, &sandbox, DEFAULT_SANDBOX_TASK_ID_TIMEOUT_SECS).await
}

fn validate_container_target_id(value: &str) -> Result<&str> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(Error::Invalid(
            "container or sandbox id cannot be empty".to_string(),
        ));
    }

    if trimmed.starts_with("ta-") || trimmed.starts_with("sb-") {
        return Ok(trimmed);
    }

    Err(Error::Invalid(
        "container or sandbox id must start with 'ta-' or 'sb-'".to_string(),
    ))
}

fn validate_exec_command(command: Vec<String>) -> Result<Vec<String>> {
    if command.is_empty() {
        return Err(Error::Invalid(
            "container exec command cannot be empty".to_string(),
        ));
    }

    if command[0].trim().is_empty() {
        return Err(Error::Invalid(
            "container exec command executable cannot be empty".to_string(),
        ));
    }

    Ok(command)
}

fn container_exec_output_chunk_from_proto(batch: RuntimeOutputBatch) -> ContainerExecOutputChunk {
    let mut items: Vec<ContainerExecOutputMessage> = batch
        .items
        .into_iter()
        .map(|item| container_exec_output_message_from_proto(item, None))
        .collect();

    items.extend(batch.stdout.into_iter().map(|item| {
        container_exec_output_message_from_proto(item, Some(ContainerExecFileDescriptor::Stdout))
    }));
    items.extend(batch.stderr.into_iter().map(|item| {
        container_exec_output_message_from_proto(item, Some(ContainerExecFileDescriptor::Stderr))
    }));
    items.extend(batch.info.into_iter().map(|item| {
        container_exec_output_message_from_proto(item, Some(ContainerExecFileDescriptor::Info))
    }));

    ContainerExecOutputChunk {
        batch_index: batch.batch_index,
        exit_code: batch.exit_code,
        items,
    }
}

fn container_exec_output_message_from_proto(
    message: RuntimeOutputMessage,
    fallback_descriptor: Option<ContainerExecFileDescriptor>,
) -> ContainerExecOutputMessage {
    let mut file_descriptor = ContainerExecFileDescriptor::from_proto(message.file_descriptor);
    if matches!(file_descriptor, ContainerExecFileDescriptor::Unspecified)
        && let Some(fallback) = fallback_descriptor
    {
        file_descriptor = fallback;
    }

    let data = if message.message_bytes.is_empty() {
        message.message.into_bytes()
    } else {
        message.message_bytes
    };

    ContainerExecOutputMessage {
        file_descriptor,
        data,
    }
}

fn optional_trimmed(value: Option<String>) -> Option<String> {
    value.and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

fn required_non_empty(label: &str, value: String) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(Error::Invalid(format!("{label} cannot be empty")));
    }
    Ok(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::{
        ContainerExecFileDescriptor, ContainerExecInput, ContainerExecOptions,
        ContainerExecOutputChunk, ContainerExecOutputOption, ContainerExecOutputOptions,
        ContainerExecSession, ContainerPtyInfo, container_exec_get_output_request,
        container_exec_output_chunk_from_proto, container_exec_put_input_request,
        container_exec_request, container_exec_wait_request, container_info_from_task_stats,
        task_list_request, validate_container_target_id,
    };
    use crate::api::{RuntimeOutputBatch, RuntimeOutputMessage, TaskListRequest, TaskStats};
    use crate::error::Error;

    #[test]
    fn validate_container_target_id_accepts_task_and_sandbox_prefixes() {
        assert_eq!(validate_container_target_id("ta-123").unwrap(), "ta-123");
        assert_eq!(validate_container_target_id(" sb-456 ").unwrap(), "sb-456");
    }

    #[test]
    fn validate_container_target_id_rejects_unknown_prefix() {
        let err = validate_container_target_id("ap-123").unwrap_err();
        assert!(matches!(err, Error::Invalid(_)));
        assert!(
            err.to_string().contains("must start with 'ta-' or 'sb-'"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn task_list_request_trims_environment_name() {
        let request: TaskListRequest =
            task_list_request(super::ContainerListOptions::default().with_environment(" main "));
        assert_eq!(request.environment_name, "main");
    }

    #[test]
    fn container_info_mapping_preserves_optional_fields() {
        let info = container_info_from_task_stats(&TaskStats {
            task_id: "ta-1".to_string(),
            app_id: " ap-1 ".to_string(),
            app_description: "".to_string(),
            started_at: 10.0,
        });

        assert_eq!(info.task_id, "ta-1");
        assert_eq!(info.app_id.as_deref(), Some("ap-1"));
        assert_eq!(info.app_description, None);
        assert_eq!(info.started_at, Some(10.0));
    }

    #[test]
    fn container_exec_request_maps_fields() {
        let request = container_exec_request(
            "ta-1",
            ContainerExecOptions::default()
                .with_command(["/bin/sh", "-lc", "echo hi"])
                .with_runtime_debug(true)
                .with_stdout_output(ContainerExecOutputOption::Pipe)
                .with_stderr_output(ContainerExecOutputOption::Stdout)
                .with_timeout_secs(25)
                .with_workdir(" /tmp ")
                .with_secret_ids(["st-1", "  ", "st-2"])
                .with_pty(
                    ContainerPtyInfo::shell(30, 120)
                        .with_env_term("xterm-256color")
                        .with_no_terminate_on_idle_stdin(true),
                ),
        )
        .unwrap();

        assert_eq!(request.task_id, "ta-1");
        assert_eq!(request.command, vec!["/bin/sh", "-lc", "echo hi"]);
        assert_eq!(request.runtime_debug, true);
        assert_eq!(
            request.stdout_output,
            ContainerExecOutputOption::Pipe.to_proto()
        );
        assert_eq!(
            request.stderr_output,
            ContainerExecOutputOption::Stdout.to_proto()
        );
        assert_eq!(request.timeout_secs, 25);
        assert_eq!(request.workdir.as_deref(), Some("/tmp"));
        assert_eq!(request.secret_ids, vec!["st-1", "st-2"]);
        assert!(request.pty_info.is_some());
    }

    #[test]
    fn container_exec_request_rejects_empty_command() {
        let err = container_exec_request("ta-1", ContainerExecOptions::default()).unwrap_err();
        assert!(matches!(err, Error::Invalid(_)));
        assert!(err.to_string().contains("command cannot be empty"));
    }

    #[test]
    fn container_exec_output_request_rejects_negative_timeout() {
        let session = ContainerExecSession::new("exec-1".to_string(), "ta-1".to_string());
        let err = container_exec_get_output_request(
            &session,
            ContainerExecOutputOptions::default().with_timeout_secs(-0.5),
        )
        .unwrap_err();
        assert!(matches!(err, Error::Invalid(_)));
        assert!(err.to_string().contains("cannot be negative"));
    }

    #[test]
    fn container_exec_wait_request_rejects_negative_timeout() {
        let session = ContainerExecSession::new("exec-1".to_string(), "ta-1".to_string());
        let err = container_exec_wait_request(&session, -1.0).unwrap_err();
        assert!(matches!(err, Error::Invalid(_)));
        assert!(err.to_string().contains("cannot be negative"));
    }

    #[test]
    fn container_exec_put_input_request_maps_payload() {
        let session = ContainerExecSession::new("exec-1".to_string(), "ta-1".to_string());
        let request = container_exec_put_input_request(
            &session,
            ContainerExecInput::new("hello")
                .with_message_index(7)
                .with_eof(true),
        )
        .unwrap();

        assert_eq!(request.exec_id, "exec-1");
        let input = request.input.expect("input should be set");
        assert_eq!(input.message, b"hello");
        assert_eq!(input.message_index, 7);
        assert!(input.eof);
    }

    #[test]
    fn container_exec_output_chunk_merges_items_and_split_streams() {
        let batch = RuntimeOutputBatch {
            items: vec![RuntimeOutputMessage {
                file_descriptor: 1,
                message: "a".to_string(),
                message_bytes: vec![],
            }],
            batch_index: 4,
            exit_code: Some(0),
            stdout: vec![RuntimeOutputMessage {
                file_descriptor: 0,
                message: "".to_string(),
                message_bytes: b"b".to_vec(),
            }],
            stderr: vec![RuntimeOutputMessage {
                file_descriptor: 0,
                message: "c".to_string(),
                message_bytes: vec![],
            }],
            info: vec![RuntimeOutputMessage {
                file_descriptor: 0,
                message: "".to_string(),
                message_bytes: b"d".to_vec(),
            }],
        };

        let chunk: ContainerExecOutputChunk = container_exec_output_chunk_from_proto(batch);
        assert_eq!(chunk.batch_index, 4);
        assert_eq!(chunk.exit_code, Some(0));
        assert_eq!(chunk.items.len(), 4);
        assert_eq!(
            chunk.items[0].file_descriptor,
            ContainerExecFileDescriptor::Stdout
        );
        assert_eq!(
            chunk.items[1].file_descriptor,
            ContainerExecFileDescriptor::Stdout
        );
        assert_eq!(
            chunk.items[2].file_descriptor,
            ContainerExecFileDescriptor::Stderr
        );
        assert_eq!(
            chunk.items[3].file_descriptor,
            ContainerExecFileDescriptor::Info
        );
        assert_eq!(chunk.items[0].data, b"a");
        assert_eq!(chunk.items[1].data, b"b");
        assert_eq!(chunk.items[2].data, b"c");
        assert_eq!(chunk.items[3].data, b"d");
    }
}
