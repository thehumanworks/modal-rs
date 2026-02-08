use std::collections::HashMap;
use std::io::Write;
use std::time::Duration;

use anyhow::bail;
use modal_rs::{
    FunctionCall, FunctionFromNameOptions, ModalClient, Sandbox, SandboxExecExitStatus,
    SandboxExecOptions, SandboxPtyInfo, enable_output,
};
use serde_json::Value;

use crate::cli::{ExecArgs, PollArgs, SpawnArgs};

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

/// Quote a single argv token so that POSIX shell splitting yields the original value.
///
/// This mirrors Python's `shlex.quote` behavior and is intended to round-trip with
/// Python's `shlex.split` in `crates/asi/functions/remote.py`.
fn shell_quote(value: &str) -> String {
    if value.is_empty() {
        return "''".to_string();
    }

    if value.chars().all(is_shell_safe_char) {
        return value.to_string();
    }

    let escaped = value.replace('\'', "'\"'\"'");
    format!("'{}'", escaped)
}

fn is_shell_safe_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(c, '_' | '@' | '%' | '+' | '=' | ':' | ',' | '.' | '/' | '-')
}

fn shell_join(values: &[String]) -> String {
    values
        .iter()
        .map(|value| shell_quote(value))
        .collect::<Vec<_>>()
        .join(" ")
}

fn function_lookup_options(environment: Option<&str>) -> FunctionFromNameOptions {
    match environment {
        Some(env) => FunctionFromNameOptions::default().with_environment_name(env),
        None => FunctionFromNameOptions::default(),
    }
}

fn command_string_for_remote(raw: &[String]) -> anyhow::Result<String> {
    let command = resolve_command(raw)?;
    Ok(shell_join(&command))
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

    // Write stdout/stderr to the terminal.
    if let Some(ref stdout_bytes) = result.stdout {
        std::io::stdout().write_all(stdout_bytes)?;
    }
    if let Some(ref stderr_bytes) = result.stderr {
        std::io::stderr().write_all(stderr_bytes)?;
    }

    let exit_code = match result.exit_status {
        SandboxExecExitStatus::Code(code) => code,
        SandboxExecExitStatus::Signal(signal) => 128 + signal,
    };

    Ok(exit_code)
}

pub async fn run_remote(args: ExecArgs) -> anyhow::Result<i32> {
    validate_args(&args)?;

    let _guard = enable_output();
    let mut client = ModalClient::connect().await?;

    let remote_fn = client
        .functions()
        .from_name(
            "asi",
            "exec",
            function_lookup_options(args.environment.as_deref()),
        )
        .await?;

    let sandbox = resolve_sandbox(&mut client, &args).await?;
    let sandbox_id = sandbox.id().to_string();

    // Roundtrip-safe command string for Python's `shlex.split(...)`.
    let cmd = command_string_for_remote(&args.command)?;

    // Positional args: (sandbox_id, cmd)
    let positional = (sandbox_id, cmd);

    // Keyword args matching Python defaults
    let mut kwargs = HashMap::new();
    kwargs.insert("pty", Value::Bool(args.pty));
    kwargs.insert(
        "timeout",
        Value::Number(args.timeout.unwrap_or(3600).into()),
    );
    kwargs.insert(
        "workdir",
        Value::String(args.workdir.unwrap_or_else(|| "/workdir".to_string())),
    );

    let result: String = remote_fn
        .remote_with(&mut client, positional, kwargs)
        .await?;

    print!("{result}");
    Ok(0)
}

pub async fn run_spawn(args: SpawnArgs) -> anyhow::Result<()> {
    let _guard = enable_output();
    let mut client = ModalClient::connect().await?;

    let remote_fn = client
        .functions()
        .from_name(
            &args.app,
            &args.function,
            function_lookup_options(args.environment.as_deref()),
        )
        .await?;

    // Parse --arg KEY=VALUE pairs into kwargs with auto-coercion.
    let mut kwargs = HashMap::new();
    for kv in &args.args {
        let (key, value) = kv
            .split_once('=')
            .ok_or_else(|| anyhow::anyhow!("invalid --arg format '{}': expected KEY=VALUE", kv))?;
        kwargs.insert(key.to_string(), coerce_value(value));
    }

    // No positional args -- everything is kwargs.
    let call = remote_fn.spawn_with(&mut client, (), kwargs).await?;

    if args.json {
        let output = serde_json::json!({
            "function_call_id": call.id(),
            "app": args.app,
            "function": args.function,
        });
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        println!("{}", call.id());
    }

    Ok(())
}

/// Auto-coerce a string value to the most fitting JSON type.
fn coerce_value(s: &str) -> Value {
    match s.to_lowercase().as_str() {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        "null" | "none" => Value::Null,
        _ => {
            if let Ok(n) = s.parse::<i64>() {
                Value::Number(n.into())
            } else if let Ok(f) = s.parse::<f64>() {
                serde_json::Number::from_f64(f)
                    .map(Value::Number)
                    .unwrap_or_else(|| Value::String(s.to_string()))
            } else {
                Value::String(s.to_string())
            }
        }
    }
}

pub async fn run_poll(args: PollArgs) -> anyhow::Result<()> {
    let _guard = enable_output();
    let mut client = ModalClient::connect().await?;
    let mut call = FunctionCall::from_id(&mut client, &args.function_call_id).await?;

    let deadline = args
        .timeout
        .map(|t| tokio::time::Instant::now() + Duration::from_secs(t));

    if args.wait_until_complete {
        loop {
            if let Some(dl) = deadline
                && tokio::time::Instant::now() >= dl
            {
                if args.json {
                    let output = serde_json::json!({
                        "function_call_id": args.function_call_id,
                        "status": "timeout",
                    });
                    println!("{}", serde_json::to_string_pretty(&output)?);
                }
                bail!("poll timed out after {} seconds", args.timeout.unwrap());
            }

            match call.poll::<Value>(&mut client).await? {
                Some(result) => {
                    if args.json {
                        let output = serde_json::json!({
                            "function_call_id": args.function_call_id,
                            "status": "complete",
                            "result": result,
                        });
                        println!("{}", serde_json::to_string_pretty(&output)?);
                    } else {
                        print!("{result}");
                    }
                    return Ok(());
                }
                None => {
                    if !args.json {
                        eprintln!("{} pending...", args.function_call_id);
                    }
                    tokio::time::sleep(Duration::from_secs(args.interval)).await;
                }
            }
        }
    } else {
        match call.poll::<Value>(&mut client).await? {
            Some(result) => {
                if args.json {
                    let output = serde_json::json!({
                        "function_call_id": args.function_call_id,
                        "status": "complete",
                        "result": result,
                    });
                    println!("{}", serde_json::to_string_pretty(&output)?);
                } else {
                    print!("{result}");
                }
            }
            None => {
                if args.json {
                    let output = serde_json::json!({
                        "function_call_id": args.function_call_id,
                        "status": "pending",
                    });
                    println!("{}", serde_json::to_string_pretty(&output)?);
                } else {
                    eprintln!("{} pending", args.function_call_id);
                }
            }
        }
        Ok(())
    }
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
            remote: false,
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

    // --- remote exec helpers ---

    #[test]
    fn function_lookup_options_none() {
        let opts = function_lookup_options(None);
        assert!(opts.environment_name.is_none());
    }

    #[test]
    fn function_lookup_options_some() {
        let opts = function_lookup_options(Some("staging"));
        assert_eq!(opts.environment_name.as_deref(), Some("staging"));
    }

    #[test]
    fn command_string_for_remote_roundtrips_tokens_with_space_arg() {
        let raw = vec![
            "bash".to_string(),
            "-c".to_string(),
            "echo hello world".to_string(),
        ];
        let cmd = command_string_for_remote(&raw).unwrap();
        let roundtrip = shlex::split(&cmd).unwrap();
        assert_eq!(roundtrip, vec!["bash", "-c", "echo hello world"]);
    }

    #[test]
    fn command_string_for_remote_roundtrips_tokens_with_embedded_single_quotes() {
        let raw = vec![
            "bash".to_string(),
            "-c".to_string(),
            "echo 'hi there'".to_string(),
        ];
        let cmd = command_string_for_remote(&raw).unwrap();
        let roundtrip = shlex::split(&cmd).unwrap();
        assert_eq!(roundtrip, vec!["bash", "-c", "echo 'hi there'"]);
    }

    #[test]
    fn command_string_for_remote_roundtrips_empty_string_token() {
        let raw = vec!["printf".to_string(), "%s".to_string(), "".to_string()];
        let cmd = command_string_for_remote(&raw).unwrap();
        let roundtrip = shlex::split(&cmd).unwrap();
        assert_eq!(roundtrip, vec!["printf", "%s", ""]);
    }

    #[test]
    fn command_string_for_remote_shell_splits_single_string() {
        let raw = vec!["echo hello".to_string()];
        let cmd = command_string_for_remote(&raw).unwrap();
        let roundtrip = shlex::split(&cmd).unwrap();
        assert_eq!(roundtrip, vec!["echo", "hello"]);
    }

    #[test]
    fn shell_quote_posix_behavior() {
        assert_eq!(shell_quote(""), "''");
        assert_eq!(shell_quote("hello"), "hello");
        assert_eq!(shell_quote("hello-world_123"), "hello-world_123");
        assert_eq!(shell_quote("hello world"), "'hello world'");
        assert_eq!(shell_quote("a'b"), "'a'\"'\"'b'");
    }
}
