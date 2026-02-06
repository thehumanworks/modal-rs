use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use serde::Deserialize;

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
    /// Execute a command in a running sandbox with streaming output.
    Stream(ExecArgs),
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

    /// Additional encrypted ports to open (repeatable).
    #[arg(long = "port", value_name = "PORT")]
    pub encrypted_ports: Vec<u32>,

    /// Additional unencrypted ports to open (repeatable).
    #[arg(long = "port-plain", value_name = "PORT")]
    pub unencrypted_ports: Vec<u32>,

    /// Additional environment variables as KEY=VALUE (repeatable).
    #[arg(long = "env", value_name = "KEY=VALUE")]
    pub extra_env: Vec<String>,

    /// Additional Modal secrets by name (repeatable).
    #[arg(long = "secret", value_name = "NAME")]
    pub extra_secrets: Vec<String>,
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

    /// Command and arguments to execute (after --).
    #[arg(last = true, required = true)]
    pub command: Vec<String>,
}

#[derive(Args, Debug)]
pub struct StreamArgs {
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

    /// Command and arguments to execute (after --).
    #[arg(last = true, required = true)]
    pub command: Vec<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, ValueEnum, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SourceStrategy {
    /// Clone from git remote, apply local patches.
    GitClone,
    /// Walk CWD and upload files via sandbox filesystem.
    UploadCwd,
    /// Don't sync any code into the sandbox.
    None,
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
    fn parse_create_with_ports() {
        let cli = Cli::parse_from([
            "asi",
            "create",
            "--codex",
            "1",
            "--port",
            "9090",
            "--port",
            "9091",
            "--port-plain",
            "8443",
        ]);
        match cli.command {
            Command::Create(args) => {
                assert_eq!(args.encrypted_ports, vec![9090, 9091]);
                assert_eq!(args.unencrypted_ports, vec![8443]);
            }
            _ => panic!("expected Create subcommand"),
        }
    }

    #[test]
    fn parse_create_with_env() {
        let cli = Cli::parse_from([
            "asi", "create", "--codex", "1", "--env", "FOO=bar", "--env", "BAZ=qux",
        ]);
        match cli.command {
            Command::Create(args) => {
                assert_eq!(args.extra_env, vec!["FOO=bar", "BAZ=qux"]);
            }
            _ => panic!("expected Create subcommand"),
        }
    }

    #[test]
    fn parse_create_with_secrets() {
        let cli = Cli::parse_from([
            "asi",
            "create",
            "--codex",
            "1",
            "--secret",
            "my-secret",
            "--secret",
            "another",
        ]);
        match cli.command {
            Command::Create(args) => {
                assert_eq!(args.extra_secrets, vec!["my-secret", "another"]);
            }
            _ => panic!("expected Create subcommand"),
        }
    }

    #[test]
    fn parse_create_env_with_equals_in_value() {
        let cli = Cli::parse_from([
            "asi",
            "create",
            "--codex",
            "1",
            "--env",
            "KEY=VALUE=WITH=EQUALS",
        ]);
        match cli.command {
            Command::Create(args) => {
                assert_eq!(args.extra_env, vec!["KEY=VALUE=WITH=EQUALS"]);
            }
            _ => panic!("expected Create subcommand"),
        }
    }
}
