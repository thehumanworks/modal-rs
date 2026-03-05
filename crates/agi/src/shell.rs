use std::io::{self, IsTerminal};

use anyhow::{Context, anyhow};
use modal_rs::{
    App, ModalClient, SandboxExecExitStatus, SandboxExecOptions, SandboxExecOutputStream,
    SandboxExecStream, SandboxPtyInfo,
};
use tokio::io::{AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::time::{self, Duration, MissedTickBehavior};

use crate::sandbox::SandboxService;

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
            // Keep PTY keystrokes responsive by flushing each read chunk immediately.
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

pub fn parse_shell_command(cmd: Option<&str>) -> anyhow::Result<(Vec<String>, bool)> {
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

pub async fn run_shell(
    client: &mut ModalClient,
    app: &App,
    request: ShellRequest,
) -> anyhow::Result<()> {
    {
        let mut sandbox_service = SandboxService::new(client);
        let sandboxes = sandbox_service.list_sandboxes(app, true).await?;
        if !sandboxes
            .iter()
            .any(|sandbox| sandbox.id == request.sandbox_id)
        {
            return Err(anyhow!(
                "sandbox '{}' was not found in app '{}' ({})",
                request.sandbox_id,
                app.name,
                app.environment
            ));
        }
    }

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

fn ensure_successful_exit(exit_status: SandboxExecExitStatus) -> anyhow::Result<()> {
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
) -> anyhow::Result<()> {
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
) -> anyhow::Result<()> {
    if pending.is_empty() {
        return Ok(());
    }

    exec_stream.write_stdin(pending).await?;
    pending.clear();
    Ok(())
}

async fn forward_stdout(
    mut stream: SandboxExecOutputStream,
    flush_each_chunk: bool,
) -> anyhow::Result<()> {
    let mut stdout = tokio::io::stdout();
    let _ = forward_output_to_writer(&mut stream, &mut stdout, flush_each_chunk).await?;
    Ok(())
}

async fn forward_stderr(
    mut stream: SandboxExecOutputStream,
    flush_each_chunk: bool,
) -> anyhow::Result<()> {
    let mut stderr = tokio::io::stderr();
    let _ = forward_output_to_writer(&mut stream, &mut stderr, flush_each_chunk).await?;
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OutputForwardingStats {
    bytes: usize,
    chunks: usize,
    flushes: usize,
}

async fn forward_output_to_writer<W: AsyncWrite + Unpin>(
    stream: &mut SandboxExecOutputStream,
    writer: &mut W,
    flush_each_chunk: bool,
) -> anyhow::Result<OutputForwardingStats> {
    let mut stats = OutputForwardingStats {
        bytes: 0,
        chunks: 0,
        flushes: 0,
    };

    while let Some(chunk_result) = stream.recv().await {
        let chunk = chunk_result?;
        if chunk.is_empty() {
            continue;
        }
        writer.write_all(&chunk).await?;
        stats.bytes += chunk.len();
        stats.chunks += 1;
        if flush_each_chunk {
            writer.flush().await?;
            stats.flushes += 1;
        }
    }

    if !flush_each_chunk {
        writer.flush().await?;
        stats.flushes += 1;
    }

    Ok(stats)
}

fn build_shell_pty_info() -> SandboxPtyInfo {
    let (rows, cols) = terminal_size().unwrap_or((DEFAULT_PTY_ROWS, DEFAULT_PTY_COLS));
    let mut info = SandboxPtyInfo::shell(rows, cols);

    if let Some(term) = non_empty_env_var("TERM") {
        info = info.with_env_term(term);
    }
    if let Some(colorterm) = non_empty_env_var("COLORTERM") {
        info = info.with_env_colorterm(colorterm);
    }
    if let Some(term_program) = non_empty_env_var("TERM_PROGRAM") {
        info = info.with_env_term_program(term_program);
    }

    info
}

fn non_empty_env_var(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(unix)]
fn terminal_size() -> Option<(u32, u32)> {
    use std::mem::MaybeUninit;
    use std::os::fd::AsRawFd;

    let fd = io::stdin().as_raw_fd();
    let mut winsize = MaybeUninit::<libc::winsize>::uninit();
    let result = unsafe { libc::ioctl(fd, libc::TIOCGWINSZ, winsize.as_mut_ptr()) };
    if result != 0 {
        return None;
    }

    let winsize = unsafe { winsize.assume_init() };
    if winsize.ws_row == 0 || winsize.ws_col == 0 {
        return None;
    }

    Some((winsize.ws_row as u32, winsize.ws_col as u32))
}

#[cfg(not(unix))]
fn terminal_size() -> Option<(u32, u32)> {
    None
}

#[cfg(unix)]
struct RawTerminalGuard {
    fd: std::os::fd::RawFd,
    original_termios: libc::termios,
}

#[cfg(unix)]
impl RawTerminalGuard {
    fn maybe_enable(enabled: bool) -> anyhow::Result<Option<Self>> {
        use std::mem::MaybeUninit;
        use std::os::fd::AsRawFd;

        if !enabled {
            return Ok(None);
        }

        let fd = io::stdin().as_raw_fd();
        let mut termios = MaybeUninit::<libc::termios>::uninit();
        let get_result = unsafe { libc::tcgetattr(fd, termios.as_mut_ptr()) };
        if get_result != 0 {
            return Err(std::io::Error::last_os_error())
                .context("failed to read terminal settings");
        }

        let original_termios = unsafe { termios.assume_init() };
        let mut raw = original_termios;
        unsafe { libc::cfmakeraw(&mut raw as *mut libc::termios) };
        let set_result =
            unsafe { libc::tcsetattr(fd, libc::TCSADRAIN, &raw as *const libc::termios) };
        if set_result != 0 {
            return Err(std::io::Error::last_os_error())
                .context("failed to enable raw terminal mode");
        }

        Ok(Some(Self {
            fd,
            original_termios,
        }))
    }
}

#[cfg(unix)]
impl Drop for RawTerminalGuard {
    fn drop(&mut self) {
        let _ = unsafe {
            libc::tcsetattr(
                self.fd,
                libc::TCSADRAIN,
                &self.original_termios as *const libc::termios,
            )
        };
    }
}

#[cfg(not(unix))]
struct RawTerminalGuard;

#[cfg(not(unix))]
impl RawTerminalGuard {
    fn maybe_enable(enabled: bool) -> anyhow::Result<Option<Self>> {
        if enabled {
            return Err(anyhow!(
                "raw-terminal PTY input forwarding is only supported on Unix"
            ));
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::task::{Context as TaskContext, Poll};
    use std::time::Instant;

    use super::{OutputForwardingStats, forward_output_to_writer, parse_shell_command};
    use modal_rs::Error;
    use tokio::io::AsyncWrite;
    use tokio::sync::mpsc;

    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    struct WriterStats {
        write_calls: usize,
        flush_calls: usize,
        bytes: usize,
    }

    #[derive(Clone)]
    struct CountingWriter {
        stats: Arc<Mutex<WriterStats>>,
        flush_delay: std::time::Duration,
    }

    impl CountingWriter {
        fn new(flush_delay: std::time::Duration) -> Self {
            Self {
                stats: Arc::new(Mutex::new(WriterStats::default())),
                flush_delay,
            }
        }

        fn stats(&self) -> WriterStats {
            self.stats
                .lock()
                .expect("writer stats lock poisoned")
                .clone()
        }
    }

    impl AsyncWrite for CountingWriter {
        fn poll_write(
            self: std::pin::Pin<&mut Self>,
            _cx: &mut TaskContext<'_>,
            buf: &[u8],
        ) -> Poll<std::io::Result<usize>> {
            let len = buf.len();
            let mut stats = self.stats.lock().expect("writer stats lock poisoned");
            stats.write_calls += 1;
            stats.bytes += len;
            Poll::Ready(Ok(len))
        }

        fn poll_flush(
            self: std::pin::Pin<&mut Self>,
            _cx: &mut TaskContext<'_>,
        ) -> Poll<std::io::Result<()>> {
            if !self.flush_delay.is_zero() {
                std::thread::sleep(self.flush_delay);
            }
            let mut stats = self.stats.lock().expect("writer stats lock poisoned");
            stats.flush_calls += 1;
            Poll::Ready(Ok(()))
        }

        fn poll_shutdown(
            self: std::pin::Pin<&mut Self>,
            _cx: &mut TaskContext<'_>,
        ) -> Poll<std::io::Result<()>> {
            Poll::Ready(Ok(()))
        }
    }

    #[derive(Debug, Clone)]
    struct ForwardBenchmarkResult {
        elapsed: std::time::Duration,
        stats: OutputForwardingStats,
        writer_stats: WriterStats,
    }

    async fn run_forwarding_benchmark(
        chunk_count: usize,
        chunk_size: usize,
        flush_each_chunk: bool,
        flush_delay: std::time::Duration,
    ) -> ForwardBenchmarkResult {
        let (tx, mut rx) = mpsc::channel(1024);
        tokio::spawn(async move {
            for _ in 0..chunk_count {
                tx.send(Ok(vec![b'x'; chunk_size]))
                    .await
                    .expect("channel should stay open");
            }
        });

        let mut writer = CountingWriter::new(flush_delay);
        let started_at = Instant::now();
        let stats = forward_output_to_writer(&mut rx, &mut writer, flush_each_chunk)
            .await
            .expect("forwarding should succeed");
        let elapsed = started_at.elapsed();

        ForwardBenchmarkResult {
            elapsed,
            stats,
            writer_stats: writer.stats(),
        }
    }

    #[test]
    fn parse_shell_command_defaults_to_bash() {
        let (command, cmd_provided) =
            parse_shell_command(None).expect("default command should parse");
        assert_eq!(command, vec!["/bin/bash"]);
        assert!(!cmd_provided);
    }

    #[test]
    fn parse_shell_command_uses_shlex_for_tokenization() {
        let (command, cmd_provided) =
            parse_shell_command(Some("python -c 'print(1)'")).expect("command should parse");
        assert_eq!(command, vec!["python", "-c", "print(1)"]);
        assert!(cmd_provided);
    }

    #[test]
    fn parse_shell_command_rejects_unbalanced_quotes() {
        let result = parse_shell_command(Some("python -c 'print(1)"));
        assert!(result.is_err());
    }

    #[test]
    fn parse_shell_command_rejects_empty_result() {
        let result = parse_shell_command(Some("   "));
        assert!(result.is_err());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn benchmark_non_interactive_forwarding_flush_strategy() {
        let chunk_count = 2_000;
        let chunk_size = 256;
        let flush_delay = std::time::Duration::from_micros(100);

        let legacy = run_forwarding_benchmark(chunk_count, chunk_size, true, flush_delay).await;
        let optimized = run_forwarding_benchmark(chunk_count, chunk_size, false, flush_delay).await;

        let total_bytes = chunk_count * chunk_size;
        let bytes_per_mb = 1024.0 * 1024.0;
        let legacy_ns_per_mb =
            legacy.elapsed.as_nanos() as f64 / (total_bytes as f64 / bytes_per_mb).max(0.001);
        let optimized_ns_per_mb =
            optimized.elapsed.as_nanos() as f64 / (total_bytes as f64 / bytes_per_mb).max(0.001);

        eprintln!(
            "non-interactive-forwarding-benchmark: legacy={:?} optimized={:?} legacy_ns_per_mb={legacy_ns_per_mb:.0} optimized_ns_per_mb={optimized_ns_per_mb:.0}",
            legacy.elapsed, optimized.elapsed
        );

        assert_eq!(legacy.stats.bytes, total_bytes);
        assert_eq!(optimized.stats.bytes, total_bytes);
        assert_eq!(legacy.writer_stats.flush_calls, chunk_count);
        assert_eq!(optimized.writer_stats.flush_calls, 1);
        assert!(
            optimized.elapsed < legacy.elapsed,
            "optimized forwarding should be faster than per-chunk flush"
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn forward_output_propagates_stream_errors() {
        let (tx, mut rx) = mpsc::channel(4);
        tx.send(Err(Error::Remote("boom".to_string())))
            .await
            .expect("channel should stay open");
        drop(tx);

        let mut writer = CountingWriter::new(std::time::Duration::from_millis(0));
        let result = forward_output_to_writer(&mut rx, &mut writer, false).await;
        assert!(result.is_err());
    }
}
