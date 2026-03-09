//! Modal container/task utility APIs.

use tonic::Streaming;

use crate::FileDescriptor;
use crate::api::{
    ContainerExecGetOutputRequest, ContainerExecPutInputRequest, ContainerExecRequest,
    ContainerExecWaitRequest, ContainerStopRequest, ExecOutputOption, RuntimeInputMessage,
    RuntimeOutputBatch, RuntimeOutputMessage, SandboxGetTaskIdRequest, TaskListRequest, TaskStats,
};
use crate::client::ModalClient;
use crate::error::{Error, Result};

const DEFAULT_SANDBOX_TASK_ID_TIMEOUT_SECS: f32 = 50.0;
const DEFAULT_EXEC_WAIT_POLL_TIMEOUT_SECS: f32 = 10.0;

/// Running container metadata from `TaskList`.
#[derive(Debug, Clone, PartialEq)]
pub struct ContainerInfo {
    pub task_id: String,
    pub app_id: String,
    pub app_description: Option<String>,
    pub started_at: Option<f64>,
}

/// Output mode for `ContainerExec`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ContainerExecOutput {
    DevNull,
    #[default]
    Pipe,
    Stdout,
}

/// Options for resolving a container identifier to a task ID.
#[derive(Debug, Clone, PartialEq)]
pub struct ContainerResolveOptions {
    pub sandbox_task_timeout_secs: f32,
    pub wait_until_ready: bool,
}

impl Default for ContainerResolveOptions {
    fn default() -> Self {
        Self {
            sandbox_task_timeout_secs: DEFAULT_SANDBOX_TASK_ID_TIMEOUT_SECS,
            wait_until_ready: true,
        }
    }
}

impl ContainerResolveOptions {
    /// Set the timeout used when resolving `sb-...` sandbox IDs to task IDs.
    pub fn with_sandbox_task_timeout_secs(mut self, timeout_secs: f32) -> Self {
        self.sandbox_task_timeout_secs = timeout_secs;
        self
    }

    /// Configure whether sandbox task resolution should wait for readiness.
    pub fn with_wait_until_ready(mut self, wait_until_ready: bool) -> Self {
        self.wait_until_ready = wait_until_ready;
        self
    }
}

/// Options for `ContainerExec`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ContainerExecOptions {
    pub pty: bool,
    pub runtime_debug: bool,
    pub stdout_output: ContainerExecOutput,
    pub stderr_output: ContainerExecOutput,
    pub timeout_secs: Option<u32>,
    pub workdir: Option<String>,
    pub secret_ids: Vec<String>,
}

impl ContainerExecOptions {
    pub fn with_pty(mut self, pty: bool) -> Self {
        self.pty = pty;
        self
    }

    pub fn with_runtime_debug(mut self, runtime_debug: bool) -> Self {
        self.runtime_debug = runtime_debug;
        self
    }

    pub fn with_stdout_output(mut self, stdout_output: ContainerExecOutput) -> Self {
        self.stdout_output = stdout_output;
        self
    }

    pub fn with_stderr_output(mut self, stderr_output: ContainerExecOutput) -> Self {
        self.stderr_output = stderr_output;
        self
    }

    pub fn with_timeout_secs(mut self, timeout_secs: u32) -> Self {
        self.timeout_secs = Some(timeout_secs);
        self
    }

    pub fn with_workdir(mut self, workdir: impl Into<String>) -> Self {
        self.workdir = Some(workdir.into());
        self
    }

    pub fn with_secret_ids<I, S>(mut self, secret_ids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.secret_ids = secret_ids.into_iter().map(Into::into).collect();
        self
    }
}

/// Options for reading container-exec output.
#[derive(Debug, Clone, PartialEq)]
pub struct ContainerExecOutputOptions {
    pub timeout_secs: f32,
    pub last_batch_index: Option<u64>,
    pub file_descriptor: Option<FileDescriptor>,
    pub raw_bytes: bool,
}

impl Default for ContainerExecOutputOptions {
    fn default() -> Self {
        Self {
            timeout_secs: 2.0,
            last_batch_index: None,
            file_descriptor: None,
            raw_bytes: true,
        }
    }
}

impl ContainerExecOutputOptions {
    pub fn with_timeout_secs(mut self, timeout_secs: f32) -> Self {
        self.timeout_secs = timeout_secs;
        self
    }

    pub fn with_last_batch_index(mut self, last_batch_index: u64) -> Self {
        self.last_batch_index = Some(last_batch_index);
        self
    }

    pub fn with_file_descriptor(mut self, file_descriptor: FileDescriptor) -> Self {
        self.file_descriptor = Some(file_descriptor);
        self
    }

    pub fn with_raw_bytes(mut self, raw_bytes: bool) -> Self {
        self.raw_bytes = raw_bytes;
        self
    }
}

/// One output message from a container exec stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerExecOutputMessage {
    pub file_descriptor: FileDescriptor,
    pub message: String,
    pub message_bytes: Vec<u8>,
}

/// One batch from `ContainerExecGetOutput`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerExecOutputBatch {
    pub batch_index: u64,
    pub exit_code: Option<i32>,
    pub items: Vec<ContainerExecOutputMessage>,
    pub stdout: Vec<ContainerExecOutputMessage>,
    pub stderr: Vec<ContainerExecOutputMessage>,
    pub info: Vec<ContainerExecOutputMessage>,
}

/// Result from `ContainerExecWait`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContainerExecWaitResult {
    pub completed: bool,
    pub exit_code: Option<i32>,
}

/// Streaming output reader for a container exec session.
pub struct ContainerExecOutputStream {
    inner: Streaming<RuntimeOutputBatch>,
}

impl ContainerExecOutputStream {
    pub async fn next_batch(&mut self) -> Result<Option<ContainerExecOutputBatch>> {
        let Some(batch) = self.inner.message().await? else {
            return Ok(None);
        };
        Ok(Some(container_exec_output_batch_from_proto(batch)))
    }
}

/// Handle for a running container exec session.
#[derive(Debug, Clone)]
pub struct ContainerExecSession {
    client: ModalClient,
    exec_id: String,
    task_id: String,
}

impl ContainerExecSession {
    pub fn exec_id(&self) -> &str {
        &self.exec_id
    }

    pub fn task_id(&self) -> &str {
        &self.task_id
    }

    /// Poll completion once with the provided timeout.
    pub async fn wait(&mut self, timeout_secs: f32) -> Result<ContainerExecWaitResult> {
        let response = self
            .client
            .inner_mut()
            .container_exec_wait(ContainerExecWaitRequest {
                exec_id: self.exec_id.clone(),
                timeout: timeout_secs,
            })
            .await?
            .into_inner();

        Ok(ContainerExecWaitResult {
            completed: response.completed,
            exit_code: response.exit_code,
        })
    }

    /// Poll until completion and return the final exit code (defaults to `0` when absent).
    pub async fn wait_until_complete(&mut self) -> Result<i32> {
        loop {
            let result = self.wait(DEFAULT_EXEC_WAIT_POLL_TIMEOUT_SECS).await?;
            if result.completed {
                return Ok(result.exit_code.unwrap_or_default());
            }
        }
    }

    /// Open a server-stream of output batches.
    pub async fn output_stream(
        &mut self,
        options: ContainerExecOutputOptions,
    ) -> Result<ContainerExecOutputStream> {
        let stream = self
            .client
            .inner_mut()
            .container_exec_get_output(ContainerExecGetOutputRequest {
                exec_id: self.exec_id.clone(),
                timeout: options.timeout_secs,
                last_batch_index: options.last_batch_index.unwrap_or_default(),
                file_descriptor: options
                    .file_descriptor
                    .unwrap_or(FileDescriptor::Unspecified) as i32,
                get_raw_bytes: options.raw_bytes,
            })
            .await?
            .into_inner();

        Ok(ContainerExecOutputStream { inner: stream })
    }

    /// Send stdin bytes to the running command.
    pub async fn send_stdin(
        &mut self,
        message: impl Into<Vec<u8>>,
        message_index: u64,
        eof: bool,
    ) -> Result<()> {
        self.client
            .inner_mut()
            .container_exec_put_input(ContainerExecPutInputRequest {
                exec_id: self.exec_id.clone(),
                input: Some(RuntimeInputMessage {
                    message: message.into(),
                    message_index,
                    eof,
                }),
            })
            .await?;
        Ok(())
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

    /// List active task containers in an environment.
    pub async fn list(&mut self, environment: &str) -> Result<Vec<ContainerInfo>> {
        let response = self
            .client
            .inner_mut()
            .task_list(TaskListRequest {
                environment_name: environment.to_string(),
            })
            .await?
            .into_inner();

        Ok(response
            .tasks
            .into_iter()
            .map(container_info_from_task_stats)
            .collect())
    }

    /// Resolve a container identifier (`ta-...` or `sb-...`) to a task ID.
    pub async fn resolve_task_id(
        &mut self,
        container_id: &str,
        options: ContainerResolveOptions,
    ) -> Result<String> {
        match parse_container_identifier(container_id)? {
            ContainerIdentifier::Task(task_id) => Ok(task_id),
            ContainerIdentifier::Sandbox(sandbox_id) => {
                let response = self
                    .client
                    .inner_mut()
                    .sandbox_get_task_id(SandboxGetTaskIdRequest {
                        sandbox_id: sandbox_id.clone(),
                        timeout: Some(options.sandbox_task_timeout_secs),
                        wait_until_ready: options.wait_until_ready,
                    })
                    .await?
                    .into_inner();

                optional_string(response.task_id).ok_or_else(|| {
                    Error::Invalid(format!(
                        "sandbox '{}' does not currently have a running task",
                        sandbox_id
                    ))
                })
            }
        }
    }

    /// Start a container exec session.
    pub async fn exec(
        &mut self,
        container_id: &str,
        command: Vec<String>,
        options: ContainerExecOptions,
    ) -> Result<ContainerExecSession> {
        let task_id = self
            .resolve_task_id(container_id, ContainerResolveOptions::default())
            .await?;
        let response = self
            .client
            .inner_mut()
            .container_exec(container_exec_request(task_id.clone(), command, options)?)
            .await?
            .into_inner();

        Ok(ContainerExecSession {
            client: self.client.clone(),
            exec_id: response.exec_id,
            task_id,
        })
    }

    /// Stop a running container.
    pub async fn stop(&mut self, container_id: &str) -> Result<()> {
        let task_id = self
            .resolve_task_id(
                container_id,
                ContainerResolveOptions::default().with_wait_until_ready(false),
            )
            .await?;
        self.client
            .inner_mut()
            .container_stop(ContainerStopRequest { task_id })
            .await?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ContainerIdentifier {
    Task(String),
    Sandbox(String),
}

fn parse_container_identifier(container_id: &str) -> Result<ContainerIdentifier> {
    let trimmed = container_id.trim();
    if trimmed.is_empty() {
        return Err(Error::Invalid("container id cannot be empty".to_string()));
    }
    if trimmed.starts_with("ta-") {
        return Ok(ContainerIdentifier::Task(trimmed.to_string()));
    }
    if trimmed.starts_with("sb-") {
        return Ok(ContainerIdentifier::Sandbox(trimmed.to_string()));
    }

    Err(Error::Invalid(format!(
        "container id '{}' must start with 'ta-' (task) or 'sb-' (sandbox)",
        trimmed
    )))
}

fn container_info_from_task_stats(task: TaskStats) -> ContainerInfo {
    ContainerInfo {
        task_id: task.task_id,
        app_id: task.app_id,
        app_description: optional_string(Some(task.app_description)),
        started_at: if task.started_at > 0.0 {
            Some(task.started_at)
        } else {
            None
        },
    }
}

fn container_exec_request(
    task_id: String,
    command: Vec<String>,
    options: ContainerExecOptions,
) -> Result<ContainerExecRequest> {
    if task_id.trim().is_empty() {
        return Err(Error::Invalid("task id cannot be empty".to_string()));
    }
    if command.is_empty() {
        return Err(Error::Invalid(
            "container exec command cannot be empty".to_string(),
        ));
    }
    if command.iter().any(|part| part.trim().is_empty()) {
        return Err(Error::Invalid(
            "container exec command parts cannot be empty".to_string(),
        ));
    }

    Ok(ContainerExecRequest {
        task_id,
        command,
        pty_info: options.pty.then_some(default_shell_pty_info()),
        runtime_debug: options.runtime_debug,
        stdout_output: container_exec_output_to_proto(options.stdout_output) as i32,
        stderr_output: container_exec_output_to_proto(options.stderr_output) as i32,
        timeout_secs: options.timeout_secs.unwrap_or_default(),
        workdir: options.workdir,
        secret_ids: options.secret_ids,
        ..Default::default()
    })
}

fn container_exec_output_to_proto(value: ContainerExecOutput) -> ExecOutputOption {
    match value {
        ContainerExecOutput::DevNull => ExecOutputOption::Devnull,
        ContainerExecOutput::Pipe => ExecOutputOption::Pipe,
        ContainerExecOutput::Stdout => ExecOutputOption::Stdout,
    }
}

fn default_shell_pty_info() -> crate::api::PtyInfo {
    crate::api::PtyInfo {
        enabled: true,
        winsz_rows: 0,
        winsz_cols: 0,
        env_term: String::new(),
        env_colorterm: String::new(),
        env_term_program: String::new(),
        pty_type: crate::api::pty_info::PtyType::Shell as i32,
        no_terminate_on_idle_stdin: true,
    }
}

fn container_exec_output_batch_from_proto(batch: RuntimeOutputBatch) -> ContainerExecOutputBatch {
    ContainerExecOutputBatch {
        batch_index: batch.batch_index,
        exit_code: batch.exit_code,
        items: batch
            .items
            .into_iter()
            .map(output_message_from_proto)
            .collect(),
        stdout: batch
            .stdout
            .into_iter()
            .map(output_message_from_proto)
            .collect(),
        stderr: batch
            .stderr
            .into_iter()
            .map(output_message_from_proto)
            .collect(),
        info: batch
            .info
            .into_iter()
            .map(output_message_from_proto)
            .collect(),
    }
}

fn output_message_from_proto(message: RuntimeOutputMessage) -> ContainerExecOutputMessage {
    ContainerExecOutputMessage {
        file_descriptor: FileDescriptor::try_from(message.file_descriptor)
            .unwrap_or(FileDescriptor::Unspecified),
        message: message.message,
        message_bytes: message.message_bytes,
    }
}

fn optional_string(value: Option<String>) -> Option<String> {
    value.and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{
        ContainerExecOptions, ContainerExecOutput, ContainerIdentifier,
        container_exec_output_to_proto, container_exec_request, container_info_from_task_stats,
        parse_container_identifier,
    };
    use crate::api::{ExecOutputOption, TaskStats};
    use crate::error::Error;

    #[test]
    fn parse_container_identifier_accepts_task_and_sandbox_ids() {
        assert_eq!(
            parse_container_identifier("ta-123").unwrap(),
            ContainerIdentifier::Task("ta-123".to_string())
        );
        assert_eq!(
            parse_container_identifier("sb-123").unwrap(),
            ContainerIdentifier::Sandbox("sb-123".to_string())
        );
    }

    #[test]
    fn parse_container_identifier_rejects_invalid_prefix() {
        let err = parse_container_identifier("ap-123").unwrap_err();
        assert!(matches!(err, Error::Invalid(_)));
    }

    #[test]
    fn container_exec_request_rejects_empty_command() {
        let err = container_exec_request(
            "ta-123".to_string(),
            Vec::new(),
            ContainerExecOptions::default(),
        )
        .unwrap_err();
        assert!(matches!(err, Error::Invalid(_)));
    }

    #[test]
    fn container_exec_request_maps_runtime_fields() {
        let request = container_exec_request(
            "ta-123".to_string(),
            vec!["echo".to_string(), "hello".to_string()],
            ContainerExecOptions::default()
                .with_pty(true)
                .with_runtime_debug(true)
                .with_timeout_secs(7)
                .with_stdout_output(ContainerExecOutput::Stdout)
                .with_stderr_output(ContainerExecOutput::DevNull)
                .with_workdir("/workspace")
                .with_secret_ids(["st-1", "st-2"]),
        )
        .unwrap();
        assert_eq!(request.task_id, "ta-123");
        assert_eq!(
            request.command,
            vec!["echo".to_string(), "hello".to_string()]
        );
        assert!(request.pty_info.is_some());
        assert!(request.runtime_debug);
        assert_eq!(request.timeout_secs, 7);
        assert_eq!(request.workdir.as_deref(), Some("/workspace"));
        assert_eq!(
            request.secret_ids,
            vec!["st-1".to_string(), "st-2".to_string()]
        );
        assert_eq!(request.stdout_output, ExecOutputOption::Stdout as i32);
        assert_eq!(request.stderr_output, ExecOutputOption::Devnull as i32);
    }

    #[test]
    fn container_info_from_task_stats_normalizes_optional_fields() {
        let info = container_info_from_task_stats(TaskStats {
            task_id: "ta-1".to_string(),
            app_id: "ap-1".to_string(),
            app_description: "".to_string(),
            started_at: 0.0,
        });
        assert_eq!(info.task_id, "ta-1");
        assert_eq!(info.app_id, "ap-1");
        assert_eq!(info.app_description, None);
        assert_eq!(info.started_at, None);
    }

    #[test]
    fn exec_output_option_maps_to_proto_variants() {
        assert_eq!(
            container_exec_output_to_proto(ContainerExecOutput::Pipe),
            ExecOutputOption::Pipe
        );
        assert_eq!(
            container_exec_output_to_proto(ContainerExecOutput::DevNull),
            ExecOutputOption::Devnull
        );
        assert_eq!(
            container_exec_output_to_proto(ContainerExecOutput::Stdout),
            ExecOutputOption::Stdout
        );
    }
}
