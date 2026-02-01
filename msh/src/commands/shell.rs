use std::io::IsTerminal;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use clap::Args;
use crossterm::terminal;
use modal_rs::{ModalClient, SandboxExecOptions, SandboxPtyInfo};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::{Instant, sleep};

#[derive(Args)]
pub struct ShellArgs {
    #[arg(help = "Reference (container ID, sandbox ID, file path, or module)")]
    pub reference: Option<String>,

    #[arg(short, long, default_value = "/bin/bash", help = "Command to run")]
    pub cmd: String,

    #[arg(long, help = "Container image tag")]
    pub image: Option<String>,

    #[arg(long, help = "Python version to add")]
    pub add_python: Option<String>,

    #[arg(long, action = clap::ArgAction::Append, help = "Mount named volume")]
    pub volume: Vec<String>,

    #[arg(long, action = clap::ArgAction::Append, help = "Mount local path")]
    pub add_local: Vec<String>,

    #[arg(long, action = clap::ArgAction::Append, help = "Mount named secret")]
    pub secret: Vec<String>,

    #[arg(long, help = "CPU count")]
    pub cpu: Option<u32>,

    #[arg(long, help = "Memory in MiB")]
    pub memory: Option<u32>,

    #[arg(long, help = "GPU request")]
    pub gpu: Option<String>,

    #[arg(long, help = "Cloud provider (aws, gcp, oci, auto)")]
    pub cloud: Option<String>,

    #[arg(long, help = "Region or comma-separated list")]
    pub region: Option<String>,

    #[arg(long, help = "Run with PTY")]
    pub pty: bool,

    #[arg(short = 'm', help = "Interpret as module path")]
    pub module: bool,
}

pub async fn run(args: ShellArgs, _env: Option<String>) -> Result<()> {
    if args.module {
        bail!("Module references are not supported for shell yet.");
    }

    if args.reference.is_none() {
        bail!("Shell requires a sandbox ID reference for now (sb-...).");
    }

    let reference = args.reference.unwrap();
    if !reference.starts_with("sb-") {
        bail!("Shell currently supports sandbox IDs only (sb-...).");
    }

    let stdin_is_tty = std::io::stdin().is_terminal();
    let use_pty = args.pty || stdin_is_tty;
    if use_pty && !stdin_is_tty {
        bail!("Interactive shell requires a TTY. Run from a terminal.");
    }
    if !use_pty {
        bail!("Non-PTY shell is not implemented yet. Run from a TTY or pass --pty.");
    }

    let mut client = ModalClient::connect().await?;
    let sandbox = client.sandboxes().from_id(&reference).await?;

    let (cols, rows) = terminal::size().unwrap_or((80, 24));
    let mut pty = SandboxPtyInfo::shell(rows as u32, cols as u32);
    if let Ok(term) = std::env::var("TERM") {
        if !term.trim().is_empty() {
            pty = pty.with_env_term(term);
        }
    }
    if let Ok(colorterm) = std::env::var("COLORTERM") {
        if !colorterm.trim().is_empty() {
            pty = pty.with_env_colorterm(colorterm);
        }
    }
    if let Ok(term_program) = std::env::var("TERM_PROGRAM") {
        if !term_program.trim().is_empty() {
            pty = pty.with_env_term_program(term_program);
        }
    }

    let options = SandboxExecOptions::new(vec![args.cmd]).with_pty_info(pty);
    let mut exec = client.sandboxes().exec_stream(&sandbox, options).await?;

    let mut stdout_rx = exec
        .take_stdout()
        .context("exec stream did not provide stdout")?;
    let mut stderr_rx = exec
        .take_stderr()
        .context("exec stream did not provide stderr")?;
    let wait_handle = exec
        .take_wait()
        .context("exec stream did not provide wait handle")?;

    let _raw = RawModeGuard::enter()?;
    // TODO: Update PTY size on resize once a command router resize RPC is available.

    let (done_tx, mut done_rx) = tokio::sync::watch::channel(false);

    let mut stdin_task = tokio::spawn(async move {
        let mut stdin = tokio::io::stdin();
        let mut buf = [0u8; 4096];
        let mut batcher = StdinBatcher::new(4096);
        let mut timer_active = false;
        let timer = sleep(Duration::from_secs(3600));
        tokio::pin!(timer);
        let flush_delay = Duration::from_millis(3);

        loop {
            tokio::select! {
                _ = done_rx.changed() => break,
                _ = &mut timer, if timer_active => {
                    if !batcher.is_empty() {
                        let data = batcher.take();
                        exec.write_stdin(&data).await?;
                    }
                    timer_active = false;
                }
                read = stdin.read(&mut buf) => {
                    let n = read.context("read stdin")?;
                    if n == 0 {
                        break;
                    }
                    if batcher.push(&buf[..n]) {
                        let data = batcher.take();
                        exec.write_stdin(&data).await?;
                        timer_active = false;
                    } else if !timer_active {
                        timer.as_mut().reset(Instant::now() + flush_delay);
                        timer_active = true;
                    }
                }
            }
        }

        if !batcher.is_empty() {
            let data = batcher.take();
            exec.write_stdin(&data).await?;
        }
        exec.close_stdin().await?;
        Ok::<(), anyhow::Error>(())
    });

    let mut stdout_task = tokio::spawn(async move {
        let mut stdout = tokio::io::stdout();
        while let Some(chunk) = stdout_rx.recv().await {
            let data = chunk?;
            if !data.is_empty() {
                stdout.write_all(&data).await?;
                stdout.flush().await?;
            }
        }
        Ok::<(), anyhow::Error>(())
    });

    let mut stderr_task = tokio::spawn(async move {
        let mut stderr = tokio::io::stderr();
        while let Some(chunk) = stderr_rx.recv().await {
            let data = chunk?;
            if !data.is_empty() {
                stderr.write_all(&data).await?;
                stderr.flush().await?;
            }
        }
        Ok::<(), anyhow::Error>(())
    });

    let exit_status = match wait_handle.await {
        Ok(result) => result?,
        Err(err) => bail!("exec wait task failed: {err}"),
    };

    let _ = done_tx.send(true);
    let shutdown_timeout = Duration::from_millis(200);
    join_with_timeout("stdin", &mut stdin_task, shutdown_timeout).await?;
    join_with_timeout("stdout", &mut stdout_task, shutdown_timeout).await?;
    join_with_timeout("stderr", &mut stderr_task, shutdown_timeout).await?;

    drop(_raw);

    match exit_status {
        modal_rs::SandboxExecExitStatus::Code(code) => {
            if code != 0 {
                std::process::exit(code);
            }
        }
        modal_rs::SandboxExecExitStatus::Signal(signal) => {
            bail!("Shell terminated by signal {}", signal);
        }
    }

    Ok(())
}

struct RawModeGuard;

impl RawModeGuard {
    fn enter() -> Result<Self> {
        terminal::enable_raw_mode().context("enable raw mode")?;
        Ok(Self)
    }
}

impl Drop for RawModeGuard {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
    }
}

async fn join_with_timeout(
    label: &'static str,
    handle: &mut tokio::task::JoinHandle<Result<()>>,
    timeout: Duration,
) -> Result<()> {
    match tokio::time::timeout(timeout, &mut *handle).await {
        Ok(result) => match result {
            Ok(Ok(())) => Ok(()),
            Ok(Err(err)) => Err(err),
            Err(err) => {
                if err.is_cancelled() {
                    Ok(())
                } else {
                    bail!("{label} task panicked: {err}");
                }
            }
        },
        Err(_) => {
            handle.abort();
            Ok(())
        }
    }
}

struct StdinBatcher {
    max_bytes: usize,
    buffer: Vec<u8>,
}

impl StdinBatcher {
    fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes: max_bytes.max(1),
            buffer: Vec::new(),
        }
    }

    fn push(&mut self, data: &[u8]) -> bool {
        self.buffer.extend_from_slice(data);
        self.buffer.len() >= self.max_bytes
    }

    fn take(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.buffer)
    }

    fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::{StdinBatcher, join_with_timeout};
    use std::time::Instant;

    #[test]
    fn batcher_flushes_on_threshold() {
        let mut batcher = StdinBatcher::new(4);
        assert!(!batcher.push(b"ab"));
        assert!(batcher.push(b"cd"));
        assert_eq!(batcher.take(), b"abcd");
        assert!(batcher.is_empty());
    }

    #[test]
    fn batcher_preserves_order() {
        let mut batcher = StdinBatcher::new(8);
        assert!(!batcher.push(b"hello"));
        assert!(batcher.push(b"world"));
        assert_eq!(batcher.take(), b"helloworld");
    }

    #[test]
    #[ignore]
    fn bench_batcher_throughput() {
        let mut batcher = StdinBatcher::new(4096);
        let start = Instant::now();
        let mut flushes = 0usize;

        for _ in 0..1_000_000 {
            if batcher.push(&[b'a']) {
                batcher.take();
                flushes += 1;
            }
        }
        if !batcher.is_empty() {
            batcher.take();
            flushes += 1;
        }

        let elapsed = start.elapsed();
        eprintln!(
            "bench_batcher_throughput: flushes={}, elapsed_ms={}",
            flushes,
            elapsed.as_millis()
        );
        assert!(flushes > 0);
    }

    #[tokio::test]
    async fn join_with_timeout_aborts_long_task() {
        let mut handle = tokio::spawn(async {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            Ok::<(), anyhow::Error>(())
        });

        let start = Instant::now();
        join_with_timeout("sleep", &mut handle, std::time::Duration::from_millis(10))
            .await
            .unwrap();

        let join_err = handle.await.unwrap_err();
        assert!(join_err.is_cancelled());
        assert!(start.elapsed() < std::time::Duration::from_secs(1));
    }
}
