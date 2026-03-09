//! Sandbox filesystem helpers (no Volume required).
//!
//! These helpers wrap the ContainerFilesystemExec RPCs for file operations.

use crate::api::container_filesystem_exec_request::FileExecRequestOneof;
use crate::api::{
    ContainerFileCloseRequest, ContainerFileFlushRequest, ContainerFileLsRequest,
    ContainerFileMkdirRequest, ContainerFileOpenRequest, ContainerFileReadRequest,
    ContainerFileRmRequest, ContainerFileSeekRequest, ContainerFileWriteRequest,
    ContainerFilesystemExecGetOutputRequest, ContainerFilesystemExecRequest,
    FilesystemRuntimeOutputBatch, SeekWhence, SystemErrorCode, SystemErrorMessage,
};
use crate::client::ModalClient;
use crate::error::{Error, Result};
use crate::sandbox::{Sandbox, sandbox_task_id};
use serde::Deserialize;
use std::path::Path;
use tokio::fs as tokio_fs;
use tokio::time::{Duration, sleep};
use tonic::Streaming;

const DEFAULT_FILESYSTEM_TIMEOUT_SECS: f32 = 55.0;
const DEFAULT_FILESYSTEM_OUTPUT_RETRIES: usize = 10;
const DEFAULT_FILESYSTEM_OUTPUT_RETRY_BACKOFF_SECS: f32 = 0.5;
const DEFAULT_FILESYSTEM_OUTPUT_MAX_BACKOFF_SECS: f32 = 4.0;
const DEFAULT_SANDBOX_FILE_READ_CHUNK_BYTES: u32 = 1024 * 1024;
const DEFAULT_SANDBOX_FILE_WRITE_CHUNK_BYTES: usize = 1024 * 1024;

/// Filesystem access wrapper for a running sandbox.
#[derive(Debug, Clone)]
pub struct SandboxFilesystem {
    client: ModalClient,
    task_id: String,
}

impl SandboxFilesystem {
    /// Resolve a filesystem handle for the given sandbox.
    pub async fn new(client: &mut ModalClient, sandbox: &Sandbox) -> Result<Self> {
        let task_id = sandbox_task_id(client, sandbox, DEFAULT_FILESYSTEM_TIMEOUT_SECS).await?;
        Ok(Self {
            client: client.clone(),
            task_id,
        })
    }

    /// Open a file in the sandbox filesystem.
    pub async fn open(&mut self, path: &str, mode: &str) -> Result<SandboxFile> {
        if path.trim().is_empty() {
            return Err(Error::Invalid("path cannot be empty".to_string()));
        }
        if mode.trim().is_empty() {
            return Err(Error::Invalid("mode cannot be empty".to_string()));
        }
        let response = run_filesystem_exec(
            &mut self.client,
            &self.task_id,
            FileExecRequestOneof::FileOpenRequest(ContainerFileOpenRequest {
                file_descriptor: None,
                path: path.to_string(),
                mode: mode.to_string(),
            }),
        )
        .await?;

        let file_descriptor = response.file_descriptor.ok_or_else(|| {
            Error::Remote("filesystem open response missing file descriptor".to_string())
        })?;

        Ok(SandboxFile {
            client: self.client.clone(),
            task_id: self.task_id.clone(),
            file_descriptor,
        })
    }

    /// List the contents of a directory.
    pub async fn ls(&mut self, path: &str) -> Result<Vec<String>> {
        if path.trim().is_empty() {
            return Err(Error::Invalid("path cannot be empty".to_string()));
        }
        let response = run_filesystem_exec(
            &mut self.client,
            &self.task_id,
            FileExecRequestOneof::FileLsRequest(ContainerFileLsRequest {
                path: path.to_string(),
            }),
        )
        .await?;
        parse_ls_output(&response.output)
    }

    /// Create a directory.
    pub async fn mkdir(&mut self, path: &str, parents: bool) -> Result<()> {
        if path.trim().is_empty() {
            return Err(Error::Invalid("path cannot be empty".to_string()));
        }
        run_filesystem_exec(
            &mut self.client,
            &self.task_id,
            FileExecRequestOneof::FileMkdirRequest(ContainerFileMkdirRequest {
                path: path.to_string(),
                make_parents: parents,
            }),
        )
        .await?;
        Ok(())
    }

    /// Remove a file or directory.
    pub async fn rm(&mut self, path: &str, recursive: bool) -> Result<()> {
        if path.trim().is_empty() {
            return Err(Error::Invalid("path cannot be empty".to_string()));
        }
        run_filesystem_exec(
            &mut self.client,
            &self.task_id,
            FileExecRequestOneof::FileRmRequest(ContainerFileRmRequest {
                path: path.to_string(),
                recursive,
            }),
        )
        .await?;
        Ok(())
    }

    /// Read an entire file from the sandbox filesystem.
    pub async fn read_file(&mut self, path: &str) -> Result<Vec<u8>> {
        let mut file = self.open(path, "rb").await?;
        let read_result = async {
            let mut output = Vec::new();
            loop {
                let chunk = file
                    .read(Some(DEFAULT_SANDBOX_FILE_READ_CHUNK_BYTES))
                    .await?;
                if chunk.is_empty() {
                    break;
                }
                output.extend_from_slice(&chunk);
            }
            Ok(output)
        }
        .await;

        let close_result = file.close().await;
        match (read_result, close_result) {
            (Ok(bytes), Ok(())) => Ok(bytes),
            (Err(err), _) => Err(err),
            (Ok(_), Err(err)) => Err(err),
        }
    }

    /// Write an entire file in the sandbox filesystem.
    pub async fn write_file(&mut self, path: &str, data: &[u8], overwrite: bool) -> Result<()> {
        if path.trim().is_empty() {
            return Err(Error::Invalid("path cannot be empty".to_string()));
        }

        if !overwrite {
            match self.open(path, "rb").await {
                Ok(mut file) => {
                    let _ = file.close().await;
                    return Err(Error::Invalid(format!("{path} already exists")));
                }
                Err(Error::SandboxFilesystem {
                    code: SystemErrorCode::Noent,
                    ..
                }) => {}
                Err(err) => return Err(err),
            }
        }

        let mut file = self.open(path, "wb").await?;
        let write_result = async {
            for chunk in data.chunks(DEFAULT_SANDBOX_FILE_WRITE_CHUNK_BYTES) {
                file.write(chunk).await?;
            }
            file.flush().await
        }
        .await;

        let close_result = file.close().await;
        match (write_result, close_result) {
            (Ok(()), Ok(())) => Ok(()),
            (Err(err), _) => Err(err),
            (Ok(()), Err(err)) => Err(err),
        }
    }

    /// Copy a file from the sandbox filesystem to a local path.
    pub async fn copy_file_to_local(
        &mut self,
        remote_path: &str,
        local_path: &Path,
        overwrite: bool,
    ) -> Result<()> {
        let bytes = self.read_file(remote_path).await?;
        if local_path.exists() && !overwrite {
            return Err(Error::Invalid(format!(
                "{} already exists",
                local_path.display()
            )));
        }
        if let Some(parent) = local_path.parent() {
            tokio_fs::create_dir_all(parent)
                .await
                .map_err(|err| Error::Config(err.to_string()))?;
        }
        tokio_fs::write(local_path, bytes)
            .await
            .map_err(|err| Error::Config(err.to_string()))?;
        Ok(())
    }

    /// Copy a local file into the sandbox filesystem.
    pub async fn copy_local_file(
        &mut self,
        local_path: &Path,
        remote_path: &str,
        overwrite: bool,
    ) -> Result<()> {
        let bytes = tokio_fs::read(local_path)
            .await
            .map_err(|err| Error::Config(err.to_string()))?;
        self.write_file(remote_path, &bytes, overwrite).await
    }

    /// Task ID backing this filesystem handle.
    pub fn task_id(&self) -> &str {
        &self.task_id
    }
}

/// A file handle in the sandbox filesystem.
#[derive(Debug, Clone)]
pub struct SandboxFile {
    client: ModalClient,
    task_id: String,
    file_descriptor: String,
}

impl SandboxFile {
    /// Read up to `n` bytes from the file.
    pub async fn read(&mut self, n: Option<u32>) -> Result<Vec<u8>> {
        let response = run_filesystem_exec(
            &mut self.client,
            &self.task_id,
            FileExecRequestOneof::FileReadRequest(ContainerFileReadRequest {
                file_descriptor: self.file_descriptor.clone(),
                n,
            }),
        )
        .await?;
        Ok(response.output)
    }

    /// Write bytes to the file.
    pub async fn write(&mut self, data: &[u8]) -> Result<()> {
        run_filesystem_exec(
            &mut self.client,
            &self.task_id,
            FileExecRequestOneof::FileWriteRequest(ContainerFileWriteRequest {
                file_descriptor: self.file_descriptor.clone(),
                data: data.to_vec(),
            }),
        )
        .await?;
        Ok(())
    }

    /// Flush the file.
    pub async fn flush(&mut self) -> Result<()> {
        run_filesystem_exec(
            &mut self.client,
            &self.task_id,
            FileExecRequestOneof::FileFlushRequest(ContainerFileFlushRequest {
                file_descriptor: self.file_descriptor.clone(),
            }),
        )
        .await?;
        Ok(())
    }

    /// Close the file.
    pub async fn close(&mut self) -> Result<()> {
        run_filesystem_exec(
            &mut self.client,
            &self.task_id,
            FileExecRequestOneof::FileCloseRequest(ContainerFileCloseRequest {
                file_descriptor: self.file_descriptor.clone(),
            }),
        )
        .await?;
        Ok(())
    }

    /// Seek within the file.
    pub async fn seek(&mut self, offset: i32, whence: SeekWhence) -> Result<()> {
        run_filesystem_exec(
            &mut self.client,
            &self.task_id,
            FileExecRequestOneof::FileSeekRequest(ContainerFileSeekRequest {
                file_descriptor: self.file_descriptor.clone(),
                offset,
                whence: whence as i32,
            }),
        )
        .await?;
        Ok(())
    }

    /// Access the underlying file descriptor.
    pub fn descriptor(&self) -> &str {
        &self.file_descriptor
    }
}

struct FilesystemExecOutput {
    output: Vec<u8>,
    file_descriptor: Option<String>,
}

async fn run_filesystem_exec(
    client: &mut ModalClient,
    task_id: &str,
    request: FileExecRequestOneof,
) -> Result<FilesystemExecOutput> {
    let response = client
        .inner_mut()
        .container_filesystem_exec(ContainerFilesystemExecRequest {
            file_exec_request_oneof: Some(request),
            task_id: task_id.to_string(),
        })
        .await?
        .into_inner();

    if response.exec_id.is_empty() {
        return Err(Error::Remote(
            "filesystem exec response missing exec id".to_string(),
        ));
    }

    let output = collect_filesystem_output(client, &response.exec_id).await?;
    Ok(FilesystemExecOutput {
        output,
        file_descriptor: response.file_descriptor,
    })
}

async fn collect_filesystem_output(client: &mut ModalClient, exec_id: &str) -> Result<Vec<u8>> {
    let mut attempt = 0usize;
    let mut backoff = DEFAULT_FILESYSTEM_OUTPUT_RETRY_BACKOFF_SECS;

    loop {
        let response = client
            .inner_mut()
            .container_filesystem_exec_get_output(ContainerFilesystemExecGetOutputRequest {
                exec_id: exec_id.to_string(),
                timeout: DEFAULT_FILESYSTEM_TIMEOUT_SECS,
            })
            .await;

        let stream = match response {
            Ok(resp) => resp.into_inner(),
            Err(status) => {
                if is_retryable_status(&status) && attempt < DEFAULT_FILESYSTEM_OUTPUT_RETRIES {
                    attempt += 1;
                    sleep(Duration::from_secs_f32(backoff)).await;
                    backoff = (backoff * 2.0).min(DEFAULT_FILESYSTEM_OUTPUT_MAX_BACKOFF_SECS);
                    continue;
                }
                return Err(Error::Status(status));
            }
        };

        return drain_filesystem_stream(stream).await;
    }
}

async fn drain_filesystem_stream(
    mut stream: Streaming<FilesystemRuntimeOutputBatch>,
) -> Result<Vec<u8>> {
    let mut output = Vec::new();
    while let Some(batch) = stream.message().await? {
        if let Some(error) = batch.error {
            return Err(map_system_error(&error));
        }
        for chunk in batch.output {
            if !chunk.is_empty() {
                output.extend_from_slice(&chunk);
            }
        }
        if batch.eof {
            break;
        }
    }
    Ok(output)
}

fn is_retryable_status(status: &tonic::Status) -> bool {
    matches!(
        status.code(),
        tonic::Code::Unavailable
            | tonic::Code::DeadlineExceeded
            | tonic::Code::ResourceExhausted
            | tonic::Code::Internal
            | tonic::Code::Unknown
            | tonic::Code::Cancelled
    )
}

fn map_system_error(error: &SystemErrorMessage) -> Error {
    let code = SystemErrorCode::try_from(error.error_code).unwrap_or(SystemErrorCode::Unspecified);
    Error::SandboxFilesystem {
        code,
        message: error.error_message.clone(),
    }
}

#[derive(Deserialize)]
struct LsResponse {
    paths: Vec<String>,
}

fn parse_ls_output(bytes: &[u8]) -> Result<Vec<String>> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let response: LsResponse = serde_json::from_slice(bytes)
        .map_err(|err| Error::Remote(format!("invalid sandbox ls response: {}", err)))?;
    Ok(response.paths)
}

/// Join an `ls` entry with its parent, preserving absolute paths.
pub fn join_ls_entry(parent: &str, entry: &str) -> String {
    if entry.starts_with('/') {
        return entry.to_string();
    }
    if parent.is_empty() || parent == "/" {
        return format!("/{}", entry.trim_start_matches('/'));
    }
    format!("{}/{}", parent.trim_end_matches('/'), entry)
}

#[cfg(test)]
mod tests {
    use super::{join_ls_entry, map_system_error, parse_ls_output};
    use crate::api::{SystemErrorCode, SystemErrorMessage};
    use crate::error::Error;

    #[test]
    fn parse_ls_json_paths() {
        let data = br#"{"paths":["foo","/tmp/bar","baz"]}"#;
        let parsed = parse_ls_output(data).expect("parse ls output");
        assert_eq!(parsed, vec!["foo", "/tmp/bar", "baz"]);
    }

    #[test]
    fn join_ls_entry_handles_absolute_and_relative() {
        assert_eq!(join_ls_entry("/tmp", "foo"), "/tmp/foo");
        assert_eq!(join_ls_entry("/", "foo"), "/foo");
        assert_eq!(join_ls_entry("/tmp", "/abs/file"), "/abs/file");
    }

    #[test]
    fn map_system_error_includes_code() {
        let error = SystemErrorMessage {
            error_code: SystemErrorCode::Isdir as i32,
            error_message: "is dir".to_string(),
        };
        let mapped = map_system_error(&error);
        match mapped {
            Error::SandboxFilesystem { code, message } => {
                assert_eq!(code, SystemErrorCode::Isdir);
                assert_eq!(message, "is dir");
            }
            other => panic!("expected SandboxFilesystem error, got {:?}", other),
        }
    }
}
