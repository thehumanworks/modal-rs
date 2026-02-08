use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};

#[derive(Parser, Debug)]
#[command(name = "asi", about = "Provision Modal sandboxes for AI agents")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Create sandboxes for AI agents.
    Create(CreateArgs),
    /// Execute a command in a running sandbox.
    Exec(ExecArgs),
    /// Spawn a remote function call asynchronously (returns call ID).
    Spawn(SpawnArgs),
    /// Poll a spawned function call for its result.
    Poll(PollArgs),
    /// Manage agent container images.
    Image(ImageArgs),
}

#[derive(Args, Debug)]
pub struct CreateArgs {
    /// Number of Codex sandboxes to create.
    #[arg(long)]
    pub codex: Option<usize>,

    /// Number of Claude Code sandboxes to create.
    #[arg(long)]
    pub claude: Option<usize>,

    /// Source strategy for code delivery.
    #[arg(long, value_enum)]
    pub source: Option<SourceStrategy>,

    /// Exclude local uncommitted/unpushed changes (only meaningful with git-clone).
    #[arg(long)]
    pub no_local_changes: bool,

    /// Override image ID.
    #[arg(long)]
    pub image: Option<String>,

    /// Path to config file.
    #[arg(long, default_value = ".agents/asi/config.toml")]
    pub config: PathBuf,
}

#[derive(Args, Debug)]
pub struct ExecArgs {
    /// Sandbox ID to exec into.
    #[arg(group = "target")]
    pub sandbox_id: Option<String>,

    /// Sandbox name to exec into (requires --app).
    #[arg(long, group = "target")]
    pub name: Option<String>,

    /// App name (required when using --name).
    #[arg(long)]
    pub app: Option<String>,

    /// Modal environment.
    #[arg(long)]
    pub environment: Option<String>,

    /// Working directory for the command inside the sandbox.
    #[arg(long)]
    pub workdir: Option<String>,

    /// Timeout in seconds for the command.
    #[arg(long)]
    pub timeout: Option<u32>,

    /// Enable PTY for the exec (required for interactive tools like Claude Code).
    #[arg(long)]
    pub pty: bool,

    /// Run the command via the deployed remote Modal function instead of directly.
    #[arg(long)]
    pub remote: bool,

    /// Command and arguments to execute (after --).
    #[arg(last = true, required = true)]
    pub command: Vec<String>,
}

#[derive(Args, Debug)]
pub struct SpawnArgs {
    /// App name containing the function.
    #[arg(long, default_value = "asi")]
    pub app: String,

    /// Function name to call.
    #[arg(long, short = 'f')]
    pub function: String,

    /// Modal environment.
    #[arg(long)]
    pub environment: Option<String>,

    /// Output as JSON.
    #[arg(long)]
    pub json: bool,

    /// Arguments to pass as KEY=VALUE pairs.
    /// Auto-coerced: "true"/"false" -> bool, integers -> int,
    /// "null"/"none" -> None. Everything else is str.
    /// Repeatable: --arg sandbox_id=sb-123 --arg cmd="echo hi"
    #[arg(long = "arg", value_name = "KEY=VALUE")]
    pub args: Vec<String>,
}

#[derive(Args, Debug)]
pub struct PollArgs {
    /// Function call ID to poll (e.g. fc-...).
    pub function_call_id: String,

    /// Wait until the function call completes.
    #[arg(long)]
    pub wait_until_complete: bool,

    /// Polling interval in seconds (used with --wait-until-complete).
    #[arg(long, default_value = "1")]
    pub interval: u64,

    /// Timeout in seconds (used with --wait-until-complete).
    #[arg(long)]
    pub timeout: Option<u64>,

    /// Output as JSON.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, ValueEnum, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SourceStrategy {
    /// Clone from git remote, apply local patches.
    GitClone,
    /// Walk CWD and upload files via sandbox filesystem.
    UploadCwd,
    /// Don't sync any code into the sandbox.
    None,
}

#[derive(Args, Debug)]
pub struct ImageArgs {
    /// Target the Codex agent image.
    #[arg(long)]
    pub codex: bool,

    /// Target the Claude Code agent image.
    #[arg(long)]
    pub claude: bool,

    /// Force rebuild even if a cached image ID exists.
    #[arg(long)]
    pub rebuild: bool,

    /// Modal environment to use.
    #[arg(long, default_value = "main")]
    pub environment: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn parse_create_subcommand() {
        let cli = Cli::parse_from(["asi", "create", "--codex", "2", "--claude", "1"]);
        match cli.command {
            Command::Create(args) => {
                assert_eq!(args.codex, Some(2));
                assert_eq!(args.claude, Some(1));
                assert!(!args.no_local_changes);
            }
            _ => panic!("expected Create subcommand"),
        }
    }

    #[test]
    fn parse_create_with_source_strategy() {
        let cli = Cli::parse_from(["asi", "create", "--codex", "1", "--source", "upload-cwd"]);
        match cli.command {
            Command::Create(args) => {
                assert_eq!(args.source, Some(SourceStrategy::UploadCwd));
            }
            _ => panic!("expected Create subcommand"),
        }
    }

    #[test]
    fn parse_create_with_no_local_changes() {
        let cli = Cli::parse_from(["asi", "create", "--codex", "1", "--no-local-changes"]);
        match cli.command {
            Command::Create(args) => {
                assert!(args.no_local_changes);
            }
            _ => panic!("expected Create subcommand"),
        }
    }

    #[test]
    fn source_strategy_serializes_to_kebab_case() {
        let json = serde_json::to_string(&SourceStrategy::GitClone).unwrap();
        assert_eq!(json, "\"git-clone\"");
    }

    #[test]
    fn parse_exec_with_sandbox_id() {
        let cli = Cli::parse_from(["asi", "exec", "sb-123", "--", "bash", "-c", "echo hi"]);
        match cli.command {
            Command::Exec(args) => {
                assert_eq!(args.sandbox_id, Some("sb-123".to_string()));
                assert!(args.name.is_none());
                assert_eq!(args.command, vec!["bash", "-c", "echo hi"]);
            }
            _ => panic!("expected Exec subcommand"),
        }
    }

    #[test]
    fn parse_exec_with_name() {
        let cli = Cli::parse_from([
            "asi",
            "exec",
            "--name",
            "my-sandbox",
            "--app",
            "asi",
            "--",
            "ls",
            "-la",
        ]);
        match cli.command {
            Command::Exec(args) => {
                assert!(args.sandbox_id.is_none());
                assert_eq!(args.name, Some("my-sandbox".to_string()));
                assert_eq!(args.app, Some("asi".to_string()));
                assert_eq!(args.command, vec!["ls", "-la"]);
            }
            _ => panic!("expected Exec subcommand"),
        }
    }

    #[test]
    fn parse_exec_with_workdir_and_timeout() {
        let cli = Cli::parse_from([
            "asi",
            "exec",
            "sb-123",
            "--workdir",
            "/app",
            "--timeout",
            "60",
            "--",
            "make",
            "test",
        ]);
        match cli.command {
            Command::Exec(args) => {
                assert_eq!(args.workdir, Some("/app".to_string()));
                assert_eq!(args.timeout, Some(60));
                assert_eq!(args.command, vec!["make", "test"]);
            }
            _ => panic!("expected Exec subcommand"),
        }
    }

    #[test]
    fn exec_rejects_both_id_and_name() {
        let result = Cli::try_parse_from(["asi", "exec", "sb-123", "--name", "foo", "--", "ls"]);
        assert!(result.is_err());
    }

    #[test]
    fn exec_requires_command() {
        let result = Cli::try_parse_from(["asi", "exec", "sb-123"]);
        assert!(result.is_err());
    }

    #[test]
    fn parse_image_codex_rebuild() {
        let cli = Cli::parse_from(["asi", "image", "--codex", "--rebuild"]);
        match cli.command {
            Command::Image(args) => {
                assert!(args.codex);
                assert!(!args.claude);
                assert!(args.rebuild);
                assert_eq!(args.environment, "main");
            }
            _ => panic!("expected Image subcommand"),
        }
    }

    #[test]
    fn parse_image_claude_with_env() {
        let cli = Cli::parse_from(["asi", "image", "--claude", "--environment", "staging"]);
        match cli.command {
            Command::Image(args) => {
                assert!(!args.codex);
                assert!(args.claude);
                assert!(!args.rebuild);
                assert_eq!(args.environment, "staging");
            }
            _ => panic!("expected Image subcommand"),
        }
    }

    #[test]
    fn parse_image_both_agents() {
        let cli = Cli::parse_from(["asi", "image", "--codex", "--claude", "--rebuild"]);
        match cli.command {
            Command::Image(args) => {
                assert!(args.codex);
                assert!(args.claude);
                assert!(args.rebuild);
            }
            _ => panic!("expected Image subcommand"),
        }
    }

    // ===== Spawn Tests =====

    #[test]
    fn parse_spawn_basic() {
        let cli = Cli::parse_from([
            "asi",
            "spawn",
            "-f",
            "exec",
            "--arg",
            "sandbox_id=sb-123",
            "--arg",
            "cmd=echo hello",
        ]);
        match cli.command {
            Command::Spawn(args) => {
                assert_eq!(args.app, "asi");
                assert_eq!(args.function, "exec");
                assert!(!args.json);
                assert_eq!(args.args, vec!["sandbox_id=sb-123", "cmd=echo hello"]);
            }
            _ => panic!("expected Spawn subcommand"),
        }
    }

    #[test]
    fn parse_spawn_with_options() {
        let cli = Cli::parse_from([
            "asi",
            "spawn",
            "--app",
            "asi",
            "-f",
            "codex_exec",
            "--arg",
            "sandbox_id=sb-123",
            "--arg",
            "prompt=fix the bug",
            "--arg",
            "timeout=60",
            "--json",
        ]);
        match cli.command {
            Command::Spawn(args) => {
                assert_eq!(args.app, "asi");
                assert_eq!(args.function, "codex_exec");
                assert!(args.json);
                assert_eq!(
                    args.args,
                    vec!["sandbox_id=sb-123", "prompt=fix the bug", "timeout=60"]
                );
            }
            _ => panic!("expected Spawn subcommand"),
        }
    }

    #[test]
    fn spawn_requires_function() {
        let result = Cli::try_parse_from(["asi", "spawn", "--arg", "x=1"]);
        assert!(result.is_err());
    }

    #[test]
    fn parse_spawn_custom_app() {
        let cli = Cli::parse_from([
            "asi",
            "spawn",
            "--app",
            "my-ml-app",
            "--function",
            "train",
            "--arg",
            "epochs=100",
            "--arg",
            "lr=0.001",
        ]);
        match cli.command {
            Command::Spawn(args) => {
                assert_eq!(args.app, "my-ml-app");
                assert_eq!(args.function, "train");
                assert_eq!(args.args, vec!["epochs=100", "lr=0.001"]);
            }
            _ => panic!("expected Spawn subcommand"),
        }
    }

    // ===== Poll Tests =====

    #[test]
    fn parse_poll_basic() {
        let cli = Cli::parse_from(["asi", "poll", "fc-abc123"]);
        match cli.command {
            Command::Poll(args) => {
                assert_eq!(args.function_call_id, "fc-abc123");
                assert!(!args.wait_until_complete);
                assert_eq!(args.interval, 1);
                assert!(args.timeout.is_none());
                assert!(!args.json);
            }
            _ => panic!("expected Poll subcommand"),
        }
    }

    #[test]
    fn parse_poll_wait_until_complete() {
        let cli = Cli::parse_from([
            "asi",
            "poll",
            "fc-abc123",
            "--wait-until-complete",
            "--interval",
            "5",
            "--timeout",
            "60",
            "--json",
        ]);
        match cli.command {
            Command::Poll(args) => {
                assert_eq!(args.function_call_id, "fc-abc123");
                assert!(args.wait_until_complete);
                assert_eq!(args.interval, 5);
                assert_eq!(args.timeout, Some(60));
                assert!(args.json);
            }
            _ => panic!("expected Poll subcommand"),
        }
    }

    #[test]
    fn poll_requires_call_id() {
        let result = Cli::try_parse_from(["asi", "poll"]);
        assert!(result.is_err());
    }
}
