use std::io::Write;

use anyhow::bail;
use modal_rs::{
    ModalClient, Sandbox, SandboxExecExitStatus, SandboxExecOptions, SandboxPtyInfo, enable_output,
};

use crate::cli::ExecArgs;

/// Shell-split a single command string into argv tokens.
///
/// When the user passes a single string after `--` (e.g. `-- "echo hello"`),
/// we need to split it the same way a POSIX shell would. If multiple tokens
/// are already provided (e.g. `-- echo hello`), they are returned as-is.
fn resolve_command(raw: &[String]) -> anyhow::Result<Vec<String>> {
    if raw.is_empty() {
        bail!("command must not be empty");
    }

    // Multiple tokens already provided -- use them directly.
    if raw.len() > 1 {
        return Ok(raw.to_vec());
    }

    // Single token -- try to shell-split it.
    let single = &raw[0];
    match shlex::split(single) {
        Some(parts) if !parts.is_empty() => Ok(parts),
        Some(_) => bail!("command must not be empty after shell-splitting"),
        None => bail!("invalid shell quoting in command: {single}"),
    }
}

/// Resolve a sandbox from CLI arguments (by ID or by name).
async fn resolve_sandbox(client: &mut ModalClient, args: &ExecArgs) -> anyhow::Result<Sandbox> {
    match (&args.sandbox_id, &args.name) {
        (Some(id), None) => Ok(Sandbox::from_id(client, id).await?),
        (None, Some(name)) => {
            let app = args
                .app
                .as_deref()
                .ok_or_else(|| anyhow::anyhow!("--app is required when using --name"))?;
            let env = args.environment.as_deref();
            Ok(Sandbox::from_name(client, app, name, env).await?)
        }
        (None, None) => {
            bail!("either a sandbox ID or --name must be provided");
        }
        (Some(_), Some(_)) => {
            // Clap arg groups should prevent this, but handle it defensively.
            bail!("cannot specify both a sandbox ID and --name");
        }
    }
}

/// Validate exec arguments before making any remote calls.
fn validate_args(args: &ExecArgs) -> anyhow::Result<()> {
    if args.command.is_empty() {
        bail!("command must not be empty");
    }
    if args.name.is_some() && args.app.is_none() {
        bail!("--app is required when using --name");
    }
    if args.sandbox_id.is_none() && args.name.is_none() {
        bail!("either a sandbox ID or --name must be provided");
    }
    Ok(())
}

/// Run the exec subcommand: look up sandbox, execute command, stream output.
///
/// Returns the exit code that the process should exit with.
pub async fn run_exec(args: ExecArgs) -> anyhow::Result<i32> {
    validate_args(&args)?;

    let command = resolve_command(&args.command)?;

    let _guard = enable_output();
    let mut client = ModalClient::connect().await?;

    let sandbox = resolve_sandbox(&mut client, &args).await?;

    let mut exec_opts = SandboxExecOptions::new(command);
    if let Some(ref workdir) = args.workdir {
        exec_opts = exec_opts.with_workdir(workdir);
    }
    if let Some(timeout) = args.timeout {
        exec_opts = exec_opts.with_timeout(timeout);
    }
    if args.pty {
        // Default PTY: 24 rows x 80 cols, shell mode.
        exec_opts = exec_opts.with_pty_info(SandboxPtyInfo::shell(24, 80));
    }

    let result = sandbox.exec(&mut client, exec_opts).await?;

    // Write stdout/stderr to the terminal and flush before exit.
    if let Some(ref stdout_bytes) = result.stdout {
        let mut out = std::io::stdout();
        out.write_all(stdout_bytes)?;
        out.flush()?;
    }
    if let Some(ref stderr_bytes) = result.stderr {
        let mut err = std::io::stderr();
        err.write_all(stderr_bytes)?;
        err.flush()?;
    }

    let exit_code = match result.exit_status {
        SandboxExecExitStatus::Code(code) => code,
        SandboxExecExitStatus::Signal(signal) => 128 + signal,
    };

    Ok(exit_code)
}

pub async fn run_stream(args: ExecArgs) -> anyhow::Result<i32> {
    validate_args(&args)?;

    let command = resolve_command(&args.command)?;

    let _guard = enable_output();
    let mut client = ModalClient::connect().await?;

    let sandbox = resolve_sandbox(&mut client, &args).await?;

    let mut exec_opts = SandboxExecOptions::new(command);
    if let Some(ref workdir) = args.workdir {
        exec_opts = exec_opts.with_workdir(workdir);
    }
    if let Some(timeout) = args.timeout {
        exec_opts = exec_opts.with_timeout(timeout);
    }
    if args.pty {
        // Default PTY: 24 rows x 80 cols, shell mode.
        exec_opts = exec_opts.with_pty_info(SandboxPtyInfo::shell(24, 80));
    }

    let mut stream = sandbox.exec_stream(&mut client, exec_opts).await?;

    let mut stdout_rx = stream
        .take_stdout()
        .ok_or_else(|| anyhow::anyhow!("exec stream did not provide stdout"))?;
    let mut stderr_rx = stream
        .take_stderr()
        .ok_or_else(|| anyhow::anyhow!("exec stream did not provide stderr"))?;
    let wait_handle = stream
        .take_wait()
        .ok_or_else(|| anyhow::anyhow!("exec stream did not provide wait handle"))?;

    let stdout_task = tokio::spawn(async move {
        let mut out = tokio::io::stdout();
        while let Some(chunk) = stdout_rx.recv().await {
            let data = chunk?;
            if !data.is_empty() {
                tokio::io::AsyncWriteExt::write_all(&mut out, &data).await?;
                tokio::io::AsyncWriteExt::flush(&mut out).await?;
            }
        }
        Ok::<(), anyhow::Error>(())
    });

    let stderr_task = tokio::spawn(async move {
        let mut err = tokio::io::stderr();
        while let Some(chunk) = stderr_rx.recv().await {
            let data = chunk?;
            if !data.is_empty() {
                tokio::io::AsyncWriteExt::write_all(&mut err, &data).await?;
                tokio::io::AsyncWriteExt::flush(&mut err).await?;
            }
        }
        Ok::<(), anyhow::Error>(())
    });

    let exit_status = wait_handle.await??;

    // Wait for output tasks to finish flushing.
    if let Err(e) = stdout_task.await? {
        eprintln!("stdout stream error: {e}");
    }
    if let Err(e) = stderr_task.await? {
        eprintln!("stderr stream error: {e}");
    }

    let exit_code = match exit_status {
        SandboxExecExitStatus::Code(code) => code,
        SandboxExecExitStatus::Signal(signal) => 128 + signal,
    };

    Ok(exit_code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::ExecArgs;

    fn make_args(
        sandbox_id: Option<&str>,
        name: Option<&str>,
        app: Option<&str>,
        command: Vec<&str>,
    ) -> ExecArgs {
        ExecArgs {
            sandbox_id: sandbox_id.map(|s| s.to_string()),
            name: name.map(|s| s.to_string()),
            app: app.map(|s| s.to_string()),
            environment: None,
            workdir: None,
            timeout: None,
            pty: false,
            command: command.into_iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn validate_ok_with_sandbox_id() {
        let args = make_args(Some("sb-123"), None, None, vec!["echo", "hi"]);
        assert!(validate_args(&args).is_ok());
    }

    #[test]
    fn validate_ok_with_name_and_app() {
        let args = make_args(None, Some("my-sb"), Some("asi"), vec!["ls"]);
        assert!(validate_args(&args).is_ok());
    }

    #[test]
    fn validate_rejects_empty_command() {
        let args = make_args(Some("sb-123"), None, None, vec![]);
        let err = validate_args(&args).unwrap_err();
        assert!(err.to_string().contains("command must not be empty"));
    }

    #[test]
    fn validate_rejects_name_without_app() {
        let args = make_args(None, Some("my-sb"), None, vec!["ls"]);
        let err = validate_args(&args).unwrap_err();
        assert!(err.to_string().contains("--app is required"));
    }

    #[test]
    fn validate_rejects_no_target() {
        let args = make_args(None, None, None, vec!["ls"]);
        let err = validate_args(&args).unwrap_err();
        assert!(err.to_string().contains("sandbox ID or --name"));
    }

    // --- resolve_command tests ---

    #[test]
    fn resolve_command_multiple_tokens_passthrough() {
        let raw = vec!["echo".to_string(), "hello".to_string()];
        let result = resolve_command(&raw).unwrap();
        assert_eq!(result, vec!["echo", "hello"]);
    }

    #[test]
    fn resolve_command_single_string_splits() {
        let raw = vec!["echo hello world".to_string()];
        let result = resolve_command(&raw).unwrap();
        assert_eq!(result, vec!["echo", "hello", "world"]);
    }

    #[test]
    fn resolve_command_single_string_with_quotes() {
        let raw = vec![
            "claude --dangerously-skip-permissions --model haiku -p 'Create a haiku about pigeons'"
                .to_string(),
        ];
        let result = resolve_command(&raw).unwrap();
        assert_eq!(
            result,
            vec![
                "claude",
                "--dangerously-skip-permissions",
                "--model",
                "haiku",
                "-p",
                "Create a haiku about pigeons"
            ]
        );
    }

    #[test]
    fn resolve_command_single_string_with_double_quotes() {
        let raw = vec!["bash -c \"echo hello\"".to_string()];
        let result = resolve_command(&raw).unwrap();
        assert_eq!(result, vec!["bash", "-c", "echo hello"]);
    }

    #[test]
    fn resolve_command_empty_rejects() {
        let raw: Vec<String> = vec![];
        assert!(resolve_command(&raw).is_err());
    }

    #[test]
    fn resolve_command_single_word_passthrough() {
        let raw = vec!["ls".to_string()];
        let result = resolve_command(&raw).unwrap();
        assert_eq!(result, vec!["ls"]);
    }
}
