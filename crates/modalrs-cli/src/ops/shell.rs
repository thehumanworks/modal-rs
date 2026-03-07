use std::io::{self, IsTerminal};

use anyhow::{Context, Result, anyhow};
use modal_rs::{
    ModalClient, SandboxExecExitStatus, SandboxExecOptions, SandboxExecOutputStream,
    SandboxExecStream, SandboxPtyInfo,
};
use tokio::io::{AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::time::{self, Duration, MissedTickBehavior};

const DEFAULT_SHELL_COMMAND: &str = "/bin/bash";
const DEFAULT_PTY_ROWS: u32 = 24;
const DEFAULT_PTY_COLS: u32 = 80;
const STDIN_READ_CHUNK_BYTES: usize = 4 * 1024;
const PTY_STDIN_BATCH_FLUSH_BYTES: usize = 1;
const PTY_STDIN_BATCH_FLUSH_INTERVAL: Duration = Duration::from_millis(1);
const NONPTY_STDIN_BATCH_FLUSH_BYTES: usize = 16 * 1024;
const NONPTY_STDIN_BATCH_FLUSH_INTERVAL: Duration = Duration::from_millis(8);

#[derive(Debug, Clone)]
pub struct ShellRequest {
    pub sandbox_id: String,
    pub command: Vec<String>,
    pub cmd_provided: bool,
    pub pty: bool,
    pub task_wait_timeout_secs: f32,
}

#[derive(Debug, Clone, Copy)]
struct StdinBatchConfig {
    flush_bytes: usize,
    flush_interval: Duration,
}

impl StdinBatchConfig {
    fn for_session(pty: bool) -> Self {
        if pty {
            return Self {
                flush_bytes: PTY_STDIN_BATCH_FLUSH_BYTES,
                flush_interval: PTY_STDIN_BATCH_FLUSH_INTERVAL,
            };
        }

        Self {
            flush_bytes: NONPTY_STDIN_BATCH_FLUSH_BYTES,
            flush_interval: NONPTY_STDIN_BATCH_FLUSH_INTERVAL,
        }
    }
}

pub fn parse_shell_command(cmd: Option<&str>) -> Result<(Vec<String>, bool)> {
    let Some(raw) = cmd else {
        return Ok((vec![DEFAULT_SHELL_COMMAND.to_string()], false));
    };

    let parsed =
        shlex::split(raw).ok_or_else(|| anyhow!("failed to parse `--cmd`; check shell quoting"))?;
    if parsed.is_empty() {
        return Err(anyhow!("`--cmd` cannot resolve to an empty command"));
    }

    Ok((parsed, true))
}

pub async fn run_shell(client: &mut ModalClient, request: ShellRequest) -> Result<()> {
    let sandbox = client.sandbox().from_id(&request.sandbox_id).await?;

    let mut exec_options = SandboxExecOptions::new(request.command)
        .with_task_wait_timeout(request.task_wait_timeout_secs);
    if request.pty {
        exec_options = exec_options.with_pty_info(build_shell_pty_info());
    }

    let mut exec_stream = sandbox
        .exec_stream(client, exec_options)
        .await
        .with_context(|| {
            format!(
                "failed to start shell exec in sandbox '{}'",
                request.sandbox_id
            )
        })?;

    let stdout_stream = exec_stream
        .take_stdout()
        .context("shell exec did not expose stdout stream")?;
    let stderr_stream = exec_stream
        .take_stderr()
        .context("shell exec did not expose stderr stream")?;
    let wait_handle = exec_stream
        .take_wait()
        .context("shell exec did not expose wait handle")?;

    let flush_output_each_chunk = request.pty;
    let stdout_task = tokio::spawn(forward_stdout(stdout_stream, flush_output_each_chunk));
    let stderr_task = tokio::spawn(forward_stderr(stderr_stream, flush_output_each_chunk));

    let stdin_task = if request.cmd_provided {
        exec_stream.close_stdin().await?;
        None
    } else {
        let use_raw_terminal = request.pty && io::stdin().is_terminal();
        let stdin_batch_config = StdinBatchConfig::for_session(request.pty);
        Some(tokio::spawn(pipe_stdin_batched(
            exec_stream,
            use_raw_terminal,
            stdin_batch_config,
        )))
    };

    let exit_status = wait_handle
        .await
        .context("failed to join shell wait task")??;

    if let Some(stdin_task) = stdin_task {
        stdin_task.abort();
        match stdin_task.await {
            Ok(Ok(())) => {}
            Ok(Err(err)) => return Err(err).context("stdin forwarding failed"),
            Err(join_err) if join_err.is_cancelled() => {}
            Err(join_err) => return Err(join_err).context("stdin task failed"),
        }
    }

    stdout_task
        .await
        .context("stdout task failed to join")?
        .context("stdout forwarding failed")?;
    stderr_task
        .await
        .context("stderr task failed to join")?
        .context("stderr forwarding failed")?;

    ensure_successful_exit(exit_status)
}

fn ensure_successful_exit(exit_status: SandboxExecExitStatus) -> Result<()> {
    match exit_status {
        SandboxExecExitStatus::Code(0) => Ok(()),
        SandboxExecExitStatus::Code(code) => {
            Err(anyhow!("shell command exited with status {code}"))
        }
        SandboxExecExitStatus::Signal(signal) => {
            Err(anyhow!("shell command terminated by signal {signal}"))
        }
    }
}

async fn pipe_stdin_batched(
    mut exec_stream: SandboxExecStream,
    use_raw_terminal: bool,
    batch_config: StdinBatchConfig,
) -> Result<()> {
    let _raw_terminal = RawTerminalGuard::maybe_enable(use_raw_terminal)?;
    let mut stdin = tokio::io::stdin();
    let mut read_buf = vec![0u8; STDIN_READ_CHUNK_BYTES];
    let mut pending = Vec::with_capacity(batch_config.flush_bytes.max(1024));

    let mut flush_tick = time::interval(batch_config.flush_interval);
    flush_tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    flush_tick.tick().await;

    loop {
        tokio::select! {
            read_result = stdin.read(&mut read_buf) => {
                let bytes_read = read_result?;
                if bytes_read == 0 {
                    flush_pending_input(&mut exec_stream, &mut pending).await?;
                    exec_stream.close_stdin().await?;
                    break;
                }

                pending.extend_from_slice(&read_buf[..bytes_read]);
                if pending.len() >= batch_config.flush_bytes {
                    flush_pending_input(&mut exec_stream, &mut pending).await?;
                }
            }
            _ = flush_tick.tick(), if !pending.is_empty() => {
                flush_pending_input(&mut exec_stream, &mut pending).await?;
            }
        }
    }

    Ok(())
}

async fn flush_pending_input(
    exec_stream: &mut SandboxExecStream,
    pending: &mut Vec<u8>,
) -> Result<()> {
    if pending.is_empty() {
        return Ok(());
    }

    exec_stream.write_stdin(pending).await?;
    pending.clear();
    Ok(())
}

async fn forward_stdout(mut stream: SandboxExecOutputStream, flush_each_chunk: bool) -> Result<()> {
    let mut stdout = tokio::io::stdout();
    forward_output(&mut stream, &mut stdout, flush_each_chunk).await
}

async fn forward_stderr(mut stream: SandboxExecOutputStream, flush_each_chunk: bool) -> Result<()> {
    let mut stderr = tokio::io::stderr();
    forward_output(&mut stream, &mut stderr, flush_each_chunk).await
}

async fn forward_output<W>(
    stream: &mut SandboxExecOutputStream,
    writer: &mut W,
    flush_each_chunk: bool,
) -> Result<()>
where
    W: AsyncWrite + Unpin,
{
    while let Some(chunk) = stream.recv().await {
        let chunk = chunk?;
        writer.write_all(&chunk).await?;
        if flush_each_chunk {
            writer.flush().await?;
        }
    }
    writer.flush().await?;
    Ok(())
}

fn build_shell_pty_info() -> SandboxPtyInfo {
    #[cfg(unix)]
    {
        let (rows, cols) = terminal_size().unwrap_or((DEFAULT_PTY_ROWS, DEFAULT_PTY_COLS));
        SandboxPtyInfo::shell(rows, cols)
    }
    #[cfg(not(unix))]
    {
        SandboxPtyInfo::shell(DEFAULT_PTY_ROWS, DEFAULT_PTY_COLS)
    }
}

#[cfg(unix)]
fn terminal_size() -> Option<(u32, u32)> {
    let mut winsize = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: ioctl only writes to winsize and uses stdin fd.
    let result = unsafe { libc::ioctl(libc::STDIN_FILENO, libc::TIOCGWINSZ, &mut winsize) };
    if result == 0 && winsize.ws_row > 0 && winsize.ws_col > 0 {
        Some((u32::from(winsize.ws_row), u32::from(winsize.ws_col)))
    } else {
        None
    }
}

#[cfg(not(unix))]
fn terminal_size() -> Option<(u32, u32)> {
    None
}

struct RawTerminalGuard {
    enabled: bool,
    #[cfg(unix)]
    original_termios: Option<libc::termios>,
}

impl RawTerminalGuard {
    fn maybe_enable(enable: bool) -> Result<Self> {
        if !enable {
            return Ok(Self {
                enabled: false,
                #[cfg(unix)]
                original_termios: None,
            });
        }

        #[cfg(unix)]
        {
            let mut termios = std::mem::MaybeUninit::<libc::termios>::uninit();
            // SAFETY: tcgetattr writes into termios for stdin.
            let get_result = unsafe { libc::tcgetattr(libc::STDIN_FILENO, termios.as_mut_ptr()) };
            if get_result != 0 {
                return Err(anyhow!("failed to read terminal settings"));
            }

            // SAFETY: tcgetattr initialized termios on success above.
            let original_termios = unsafe { termios.assume_init() };
            let mut raw = original_termios;
            // SAFETY: cfmakeraw only mutates the provided termios.
            unsafe { libc::cfmakeraw(&mut raw) };
            // SAFETY: tcsetattr updates stdin terminal settings.
            let set_result =
                unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &raw as *const _) };
            if set_result != 0 {
                return Err(anyhow!("failed to enable raw terminal mode"));
            }

            Ok(Self {
                enabled: true,
                original_termios: Some(original_termios),
            })
        }

        #[cfg(not(unix))]
        {
            Err(anyhow!(
                "raw-terminal PTY input forwarding is only supported on Unix"
            ))
        }
    }
}

impl Drop for RawTerminalGuard {
    fn drop(&mut self) {
        if !self.enabled {
            return;
        }

        #[cfg(unix)]
        if let Some(original) = self.original_termios.take() {
            // SAFETY: restoring previously captured settings for stdin.
            unsafe {
                libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &original as *const _);
            }
        }
    }
}
