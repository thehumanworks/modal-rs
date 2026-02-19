use std::{collections::HashMap, io::Write};

use modal_rs::{
    App, Image, ModalClient, Sandbox, SandboxExecExitStatus, SandboxExecOutputStream,
    SandboxExecResult, SandboxExecStream, SandboxInfo, SandboxListOptions, SandboxOptions,
    SandboxVolumeMount, Secret, Volume,
};

pub async fn create_or_get_sandbox(
    client: &mut ModalClient,
    sandbox_id: Option<&str>,
    app: &App,
    image: &Image,
    options: SandboxOptions,
) -> anyhow::Result<Sandbox> {
    if let Some(sandbox_id) = sandbox_id {
        let sandbox = client.sandbox().from_id(sandbox_id).await?;
        return Ok(sandbox);
    }

    let sandbox = client.sandbox().create(app, image, options).await?;
    Ok(sandbox)
}

pub fn get_sandbox_options(
    secrets: Option<Vec<Secret>>,
    codex_config_volume: &Volume,
    workdir_volume: Option<&Volume>,
    extra_env: HashMap<String, String>,
    sandbox_name: Option<&str>,
) -> SandboxOptions {
    // Create volume mounts
    let mut volumes = Vec::with_capacity(2);
    volumes.push(SandboxVolumeMount::new(
        codex_config_volume.id(),
        "/root/.codex",
    ));
    if let Some(workdir_volume) = workdir_volume {
        volumes.push(SandboxVolumeMount::new(workdir_volume.id(), "/workspace"));
    }

    let mut env = HashMap::from_iter(vec![
        ("PATH".to_string(), "/root/.local/bin:/usr/local/bin:/usr/local/sbin:/root/.cargo/bin:/usr/sbin:/usr/bin:/sbin:/bin".to_string()),
        ("IS_SANDBOX".to_string(), "1".to_string()),
        ("HOME".to_string(), "/root".to_string()),
        ("GH_PROMPT_DISABLED".to_string(), "1".to_string()),
        ("GIT_TERMINAL_PROMPT".to_string(), "0".to_string()),
    ]);
    env.extend(extra_env);

    let mut options = SandboxOptions::default()
        .with_encrypted_ports(vec![3000, 4093, 5173, 8000, 8080])
        .with_unencrypted_ports(vec![22])
        .with_timeout(86400)
        .with_idle_timeout(7200)
        .with_env(env)
        .with_volumes(volumes)
        .with_workdir("/workspace");

    if let Some(secrets) = secrets {
        options = options.with_secrets(secrets);
    }
    if let Some(sandbox_name) = sandbox_name {
        options = options.with_name(sandbox_name.to_string());
    }

    options
}

fn running_sandbox_list_options(app: &App) -> SandboxListOptions {
    SandboxListOptions {
        app_id: Some(app.id.clone()),
        environment_name: Some(app.environment.clone()),
        include_finished: false,
        before_timestamp: None,
        tags: Vec::new(),
    }
}

pub async fn list_running_sandboxes(
    client: &mut ModalClient,
    app: &App,
) -> anyhow::Result<Vec<SandboxInfo>> {
    let options = running_sandbox_list_options(app);
    let sandboxes = client.sandbox().list(options).await?;
    Ok(sandboxes)
}

pub async fn terminate_sandbox_by_id(
    client: &mut ModalClient,
    sandbox_id: &str,
) -> anyhow::Result<()> {
    let sandbox = client.sandbox().from_id(sandbox_id).await?;
    sandbox.terminate(client).await?;
    Ok(())
}

pub async fn terminate_all_sandboxes(
    client: &mut ModalClient,
    app: &App,
) -> anyhow::Result<Vec<String>> {
    let sandboxes = list_running_sandboxes(client, app).await?;
    let mut terminated_sandbox_ids = Vec::with_capacity(sandboxes.len());

    for sandbox in sandboxes {
        terminate_sandbox_by_id(client, &sandbox.id).await?;
        terminated_sandbox_ids.push(sandbox.id);
    }

    Ok(terminated_sandbox_ids)
}

struct ExecStreamParts {
    stdout: SandboxExecOutputStream,
    stderr: SandboxExecOutputStream,
    wait: tokio::task::JoinHandle<modal_rs::Result<SandboxExecExitStatus>>,
}

fn take_exec_stream_parts(exec: &mut SandboxExecStream) -> anyhow::Result<ExecStreamParts> {
    let stdout = exec
        .take_stdout()
        .ok_or_else(|| anyhow::anyhow!("stdout stream was not configured"))?;
    let stderr = exec
        .take_stderr()
        .ok_or_else(|| anyhow::anyhow!("stderr stream was not configured"))?;
    let wait = exec
        .take_wait()
        .ok_or_else(|| anyhow::anyhow!("exec wait handle was not available"))?;
    Ok(ExecStreamParts {
        stdout,
        stderr,
        wait,
    })
}

async fn drain_exec_stream_parts<WOut, WErr>(
    parts: ExecStreamParts,
    stdout_writer: &mut WOut,
    stderr_writer: &mut WErr,
) -> anyhow::Result<SandboxExecExitStatus>
where
    WOut: Write,
    WErr: Write,
{
    let ExecStreamParts {
        mut stdout,
        mut stderr,
        wait,
    } = parts;
    let mut stdout_open = true;
    let mut stderr_open = true;

    while stdout_open || stderr_open {
        tokio::select! {
            chunk = stdout.recv(), if stdout_open => {
                match chunk {
                    Some(Ok(bytes)) => {
                        stdout_writer.write_all(&bytes)?;
                        stdout_writer.flush()?;
                    }
                    Some(Err(err)) => return Err(anyhow::anyhow!("stdout stream error: {}", err)),
                    None => stdout_open = false,
                }
            }
            chunk = stderr.recv(), if stderr_open => {
                match chunk {
                    Some(Ok(bytes)) => {
                        stderr_writer.write_all(&bytes)?;
                        stderr_writer.flush()?;
                    }
                    Some(Err(err)) => return Err(anyhow::anyhow!("stderr stream error: {}", err)),
                    None => stderr_open = false,
                }
            }
        }
    }

    let exit_status = wait
        .await
        .map_err(|err| anyhow::anyhow!("wait join failed: {}", err))??;
    Ok(exit_status)
}

pub async fn drain_exec_stream_to_writers<WOut, WErr>(
    exec: &mut SandboxExecStream,
    stdout_writer: &mut WOut,
    stderr_writer: &mut WErr,
) -> anyhow::Result<SandboxExecExitStatus>
where
    WOut: Write,
    WErr: Write,
{
    let parts = take_exec_stream_parts(exec)?;
    drain_exec_stream_parts(parts, stdout_writer, stderr_writer).await
}

pub async fn drain_exec_stream_to_stdio(
    exec: &mut SandboxExecStream,
) -> anyhow::Result<SandboxExecExitStatus> {
    let mut stdout = std::io::stdout();
    let mut stderr = std::io::stderr();
    drain_exec_stream_to_writers(exec, &mut stdout, &mut stderr).await
}

pub fn write_exec_result_to_writers<WOut, WErr>(
    result: &SandboxExecResult,
    stdout_writer: &mut WOut,
    stderr_writer: &mut WErr,
) -> anyhow::Result<()>
where
    WOut: Write,
    WErr: Write,
{
    if let Some(stdout) = result.stdout.as_ref() {
        stdout_writer.write_all(stdout)?;
        stdout_writer.flush()?;
    }
    if let Some(stderr) = result.stderr.as_ref() {
        stderr_writer.write_all(stderr)?;
        stderr_writer.flush()?;
    }
    Ok(())
}

pub fn write_exec_result_to_stdio(result: &SandboxExecResult) -> anyhow::Result<()> {
    let mut stdout = std::io::stdout();
    let mut stderr = std::io::stderr();
    write_exec_result_to_writers(result, &mut stdout, &mut stderr)
}

#[cfg(test)]
mod tests {
    use super::{
        ExecStreamParts, drain_exec_stream_parts, running_sandbox_list_options,
        write_exec_result_to_writers,
    };
    use modal_rs::{App, Error, SandboxExecExitStatus, SandboxExecResult};
    use tokio::sync::mpsc;

    #[tokio::test]
    async fn drain_exec_stream_parts_writes_streams_and_returns_exit_status() {
        let (stdout_tx, stdout_rx) = mpsc::channel(4);
        let (stderr_tx, stderr_rx) = mpsc::channel(4);

        stdout_tx.send(Ok(b"hello ".to_vec())).await.unwrap();
        stdout_tx.send(Ok(b"world".to_vec())).await.unwrap();
        drop(stdout_tx);

        stderr_tx.send(Ok(b"warn".to_vec())).await.unwrap();
        drop(stderr_tx);

        let wait = tokio::spawn(async { Ok::<_, Error>(SandboxExecExitStatus::Code(0)) });
        let parts = ExecStreamParts {
            stdout: stdout_rx,
            stderr: stderr_rx,
            wait,
        };

        let mut stdout_buf = Vec::new();
        let mut stderr_buf = Vec::new();
        let exit_status = drain_exec_stream_parts(parts, &mut stdout_buf, &mut stderr_buf)
            .await
            .unwrap();

        assert_eq!(exit_status, SandboxExecExitStatus::Code(0));
        assert_eq!(stdout_buf, b"hello world");
        assert_eq!(stderr_buf, b"warn");
    }

    #[tokio::test]
    async fn drain_exec_stream_parts_propagates_stream_error() {
        let (stdout_tx, stdout_rx) = mpsc::channel(1);
        let (stderr_tx, stderr_rx) = mpsc::channel(1);

        stdout_tx
            .send(Err(Error::Remote("stdout failed".to_string())))
            .await
            .unwrap();
        drop(stdout_tx);
        drop(stderr_tx);

        let wait = tokio::spawn(async { Ok::<_, Error>(SandboxExecExitStatus::Code(0)) });
        let parts = ExecStreamParts {
            stdout: stdout_rx,
            stderr: stderr_rx,
            wait,
        };

        let mut stdout_buf = Vec::new();
        let mut stderr_buf = Vec::new();
        let err = drain_exec_stream_parts(parts, &mut stdout_buf, &mut stderr_buf)
            .await
            .unwrap_err();

        assert!(err.to_string().contains("stdout stream error"));
    }

    #[tokio::test]
    async fn drain_exec_stream_parts_reports_wait_join_failure() {
        let (stdout_tx, stdout_rx) = mpsc::channel(1);
        let (stderr_tx, stderr_rx) = mpsc::channel(1);
        drop(stdout_tx);
        drop(stderr_tx);

        let wait = tokio::spawn(async move {
            panic!("task panicked");
            #[allow(unreachable_code)]
            Ok::<SandboxExecExitStatus, modal_rs::Error>(SandboxExecExitStatus::Code(0))
        });
        let parts = ExecStreamParts {
            stdout: stdout_rx,
            stderr: stderr_rx,
            wait,
        };

        let mut stdout_buf = Vec::new();
        let mut stderr_buf = Vec::new();
        let err = drain_exec_stream_parts(parts, &mut stdout_buf, &mut stderr_buf)
            .await
            .unwrap_err();

        assert!(err.to_string().contains("wait join failed"));
    }

    #[test]
    fn write_exec_result_to_writers_writes_stdout_and_stderr() {
        let result = SandboxExecResult {
            exec_id: "exec-1".to_string(),
            exit_status: SandboxExecExitStatus::Code(0),
            stdout: Some(b"stdout".to_vec()),
            stderr: Some(b"stderr".to_vec()),
        };

        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        write_exec_result_to_writers(&result, &mut stdout, &mut stderr).unwrap();

        assert_eq!(stdout, b"stdout");
        assert_eq!(stderr, b"stderr");
    }

    #[test]
    fn running_sandbox_list_options_scopes_to_app_and_environment() {
        let app = App::new("ap-123", "agent", "main");
        let options = running_sandbox_list_options(&app);

        assert_eq!(options.app_id.as_deref(), Some("ap-123"));
        assert_eq!(options.environment_name.as_deref(), Some("main"));
        assert!(!options.include_finished);
        assert!(options.before_timestamp.is_none());
        assert!(options.tags.is_empty());
    }
}
