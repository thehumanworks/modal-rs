use std::io::IsTerminal;

use anyhow::{Context, anyhow};
use clap::{ArgAction, ArgGroup, Args, Parser, Subcommand, ValueEnum};
use colored::Colorize;
use modal_rs::{App, AppOptions, ModalClient, SandboxTunnel};

use crate::image::{ImageService, ManagedImageKind};
use crate::sandbox::{SandboxKind, SandboxPortConfig, SandboxService};
use crate::shell::{ShellRequest, parse_shell_command, run_shell};

const SSH_PORT: u32 = 22;
const DEFAULT_TUNNEL_TIMEOUT_SECS: f32 = 50.0;

#[derive(Debug, Parser)]
#[command(name = "agi")]
#[command(about = "Manage AGI images and sandboxes on Modal", long_about = None)]
#[command(version)]
pub struct Cli {
    #[arg(long, global = true, default_value = "agi")]
    app: String,
    #[arg(long, global = true, default_value = "main")]
    environment: String,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    Image(ImageCommand),
    Sandbox(SandboxCommand),
    Shell(ShellArgs),
}

#[derive(Debug, Args)]
struct ImageCommand {
    #[command(subcommand)]
    command: ImageSubcommand,
}

#[derive(Debug, Subcommand)]
enum ImageSubcommand {
    Build(ImageBuildArgs),
    Id(ImageIdArgs),
}

#[derive(Debug, Args)]
struct ImageBuildArgs {
    #[arg(value_enum)]
    kind: ImageKindArg,
}

#[derive(Debug, Args)]
struct ImageIdArgs {
    #[arg(value_enum)]
    kind: ImageKindArg,
}

#[derive(Debug, Args)]
struct SandboxCommand {
    #[command(subcommand)]
    command: SandboxSubcommand,
}

#[derive(Debug, Subcommand)]
enum SandboxSubcommand {
    Create(SandboxCreateArgs),
    Terminate(SandboxTerminateArgs),
    List(SandboxListArgs),
    TunnelInfo(SandboxTunnelInfoArgs),
}

#[derive(Debug, Args)]
struct SandboxCreateArgs {
    #[arg(long, value_enum, default_value_t = ImageKindArg::Codex)]
    image: ImageKindArg,
    #[arg(long)]
    name: Option<String>,
    #[arg(
        long = "encrypted-port",
        action = ArgAction::Append,
        value_parser = clap::value_parser!(u32).range(1..=65535)
    )]
    encrypted_ports: Vec<u32>,
    #[arg(
        long = "unencrypted-port",
        action = ArgAction::Append,
        value_parser = clap::value_parser!(u32).range(1..=65535)
    )]
    unencrypted_ports: Vec<u32>,
    #[arg(
        long = "h2-port",
        action = ArgAction::Append,
        value_parser = clap::value_parser!(u32).range(1..=65535)
    )]
    h2_ports: Vec<u32>,
}

#[derive(Debug, Args)]
#[command(group(
    ArgGroup::new("target")
        .required(true)
        .args(["id", "all"]),
))]
struct SandboxTerminateArgs {
    #[arg(long)]
    id: Option<String>,
    #[arg(long)]
    all: bool,
}

#[derive(Debug, Args)]
struct SandboxListArgs {
    #[arg(long)]
    include_finished: bool,
}

#[derive(Debug, Args)]
struct SandboxTunnelInfoArgs {
    #[arg(long)]
    id: String,
    #[arg(long, default_value_t = DEFAULT_TUNNEL_TIMEOUT_SECS)]
    timeout_secs: f32,
}

#[derive(Debug, Args)]
struct ShellArgs {
    #[arg(help = "Sandbox ID to attach to")]
    id: String,
    #[arg(
        short = 'c',
        long = "cmd",
        help = "Command string to execute (parsed with shell-like quoting)"
    )]
    cmd: Option<String>,
    #[arg(
        long,
        action = ArgAction::Set,
        default_value_t = true,
        help = "Run the command with a PTY (default true; use `--pty false` to disable)"
    )]
    pty: bool,
    #[arg(
        long,
        default_value_t = DEFAULT_TUNNEL_TIMEOUT_SECS,
        help = "Seconds to wait for sandbox task readiness before starting exec"
    )]
    task_wait_timeout_secs: f32,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum ImageKindArg {
    Base,
    Codex,
    Claude,
    Cursor,
}

impl From<ImageKindArg> for ManagedImageKind {
    fn from(value: ImageKindArg) -> Self {
        match value {
            ImageKindArg::Base => ManagedImageKind::Base,
            ImageKindArg::Codex => ManagedImageKind::Codex,
            ImageKindArg::Claude => ManagedImageKind::Claude,
            ImageKindArg::Cursor => ManagedImageKind::Cursor,
        }
    }
}

impl From<ImageKindArg> for SandboxKind {
    fn from(value: ImageKindArg) -> Self {
        match value {
            ImageKindArg::Base => SandboxKind::Base,
            ImageKindArg::Codex => SandboxKind::Codex,
            ImageKindArg::Claude => SandboxKind::Claude,
            ImageKindArg::Cursor => SandboxKind::Cursor,
        }
    }
}

pub async fn run() -> anyhow::Result<()> {
    colored::control::set_override(std::io::stdout().is_terminal());
    let cli = Cli::parse();

    let app_options = if command_requires_app_create(&cli.command) {
        AppOptions::create_if_missing()
    } else {
        AppOptions::default()
    };

    let mut client = ModalClient::connect().await?;
    let app = client
        .apps()
        .from_name(&cli.app, &cli.environment, app_options)
        .await
        .with_context(|| {
            format!(
                "failed to load app '{}' in environment '{}'",
                cli.app, cli.environment
            )
        })?;

    match cli.command {
        Command::Image(image_command) => run_image_command(&mut client, &app, image_command).await,
        Command::Sandbox(sandbox_command) => {
            run_sandbox_command(&mut client, &app, sandbox_command).await
        }
        Command::Shell(shell_args) => run_shell_command(&mut client, &app, shell_args).await,
    }
}

async fn run_image_command(
    client: &mut ModalClient,
    app: &App,
    image_command: ImageCommand,
) -> anyhow::Result<()> {
    let mut image_service = ImageService::new(client);

    match image_command.command {
        ImageSubcommand::Build(args) => {
            let kind = ManagedImageKind::from(args.kind);

            let _output_guard = modal_rs::enable_output();
            ImageService::confirm_output_enabled()?;
            let image_id = match kind {
                ManagedImageKind::Base => image_service.build_base_image(app, true).await?,
                ManagedImageKind::Codex => image_service.build_codex_image(app, true).await?,
                ManagedImageKind::Claude => image_service.build_claude_image(app, true).await?,
                ManagedImageKind::Cursor => image_service.build_cursor_image(app, true).await?,
            }
            .id()?
            .to_string();

            println!("{} {}", kind.alias().cyan().bold(), image_id.green());
            Ok(())
        }
        ImageSubcommand::Id(args) => {
            let kind = ManagedImageKind::from(args.kind);
            let Some(image_id) = image_service.get_saved_image_id(app, kind).await? else {
                return Err(anyhow!(
                    "No saved image_id found for '{}'. Run `agi image build` first.",
                    kind.alias()
                ));
            };

            println!("{image_id}");
            Ok(())
        }
    }
}

async fn run_sandbox_command(
    client: &mut ModalClient,
    app: &App,
    sandbox_command: SandboxCommand,
) -> anyhow::Result<()> {
    match sandbox_command.command {
        SandboxSubcommand::Create(args) => {
            let image_kind = ManagedImageKind::from(args.image);
            let sandbox_kind = SandboxKind::from(args.image);
            let port_config = SandboxPortConfig::new(
                non_empty_ports(args.encrypted_ports),
                non_empty_ports(args.unencrypted_ports),
                non_empty_ports(args.h2_ports),
            );

            let image = {
                let mut image_service = ImageService::new(client);
                image_service
                    .get_image_from_config(app, image_kind)
                    .await
                    .with_context(|| {
                        format!(
                            "No saved image_id found for '{}'. Run `agi image build` first.",
                            image_kind.alias()
                        )
                    })?
            };

            let sandbox = {
                let mut sandbox_service = SandboxService::new(client);
                sandbox_service
                    .create_sandbox(app, &image, sandbox_kind, args.name.as_deref(), port_config)
                    .await?
            };

            println!("{} {}", "sandbox".cyan().bold(), sandbox.id().green());
            Ok(())
        }
        SandboxSubcommand::Terminate(args) => {
            let mut sandbox_service = SandboxService::new(client);
            if args.all {
                let terminated = sandbox_service.terminate_all_sandboxes(app).await?;
                println!(
                    "{} {}",
                    "terminated".cyan().bold(),
                    terminated.to_string().green()
                );
                return Ok(());
            }

            let sandbox_id = args
                .id
                .as_deref()
                .ok_or_else(|| anyhow!("`--id` is required unless `--all` is provided"))?;
            sandbox_service.terminate_sandbox(app, sandbox_id).await?;
            println!("{} {}", "terminated".cyan().bold(), sandbox_id.green());
            Ok(())
        }
        SandboxSubcommand::List(args) => {
            let mut sandbox_service = SandboxService::new(client);
            let sandboxes = sandbox_service
                .list_sandboxes(app, args.include_finished)
                .await?;

            if sandboxes.is_empty() {
                println!("{}", "no sandboxes found".yellow());
                return Ok(());
            }

            for sandbox in sandboxes {
                let name = sandbox.name.unwrap_or_else(|| "-".to_string());
                println!("{}\t{}", sandbox.id.green(), name);
            }
            Ok(())
        }
        SandboxSubcommand::TunnelInfo(args) => {
            let mut sandbox_service = SandboxService::new(client);
            let tunnels = sandbox_service
                .get_sandbox_tunnels(app, &args.id, args.timeout_secs)
                .await?;
            print_tunnel_info(&args.id, &tunnels);
            Ok(())
        }
    }
}

async fn run_shell_command(
    client: &mut ModalClient,
    app: &App,
    shell_args: ShellArgs,
) -> anyhow::Result<()> {
    let (command, cmd_provided) = parse_shell_command(shell_args.cmd.as_deref())?;
    run_shell(
        client,
        app,
        ShellRequest {
            sandbox_id: shell_args.id,
            command,
            cmd_provided,
            pty: shell_args.pty,
            task_wait_timeout_secs: shell_args.task_wait_timeout_secs,
        },
    )
    .await
}

fn command_requires_app_create(command: &Command) -> bool {
    match command {
        Command::Image(image_command) => matches!(image_command.command, ImageSubcommand::Build(_)),
        Command::Sandbox(sandbox_command) => {
            matches!(sandbox_command.command, SandboxSubcommand::Create(_))
        }
        Command::Shell(_) => false,
    }
}

fn non_empty_ports(ports: Vec<u32>) -> Option<Vec<u32>> {
    if ports.is_empty() { None } else { Some(ports) }
}

fn tunnel_https_url(tunnel: &SandboxTunnel) -> String {
    if tunnel.port == 443 {
        format!("https://{}", tunnel.host)
    } else {
        format!("https://{}:{}", tunnel.host, tunnel.port)
    }
}

fn tunnel_ssh_command(tunnel: &SandboxTunnel) -> Option<String> {
    match (&tunnel.unencrypted_host, tunnel.unencrypted_port) {
        (Some(host), Some(port)) => Some(format!("ssh -p {port} root@{host}")),
        _ => None,
    }
}

fn print_tunnel_info(sandbox_id: &str, tunnels: &std::collections::HashMap<u32, SandboxTunnel>) {
    println!("{} {}", "sandbox".cyan().bold(), sandbox_id.green());

    if let Some(tunnel) = tunnels.get(&SSH_PORT) {
        match tunnel_ssh_command(tunnel) {
            Some(command) => println!("{} {command}", "ssh".cyan().bold()),
            None => println!(
                "{} {}",
                "ssh".cyan().bold(),
                "container port 22 is not exposed as unencrypted TCP".yellow()
            ),
        }
    } else {
        println!(
            "{} {}",
            "ssh".cyan().bold(),
            "container port 22 is not exposed".yellow()
        );
    }

    if tunnels.is_empty() {
        println!("{}", "no tunnels found".yellow());
        return;
    }

    println!("{}", "tunnels".cyan().bold());
    println!("container_port\thttps_url\ttls_socket\tunencrypted_socket");

    let mut ordered: Vec<&SandboxTunnel> = tunnels.values().collect();
    ordered.sort_by_key(|tunnel| tunnel.container_port);

    for tunnel in ordered {
        let tls_socket = format!("{}:{}", tunnel.host, tunnel.port);
        let unencrypted_socket = match (&tunnel.unencrypted_host, tunnel.unencrypted_port) {
            (Some(host), Some(port)) => format!("{host}:{port}"),
            _ => "-".to_string(),
        };

        println!(
            "{}\t{}\t{}\t{}",
            tunnel.container_port,
            tunnel_https_url(tunnel),
            tls_socket,
            unencrypted_socket
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{Cli, Command, SandboxSubcommand, non_empty_ports, tunnel_ssh_command};
    use clap::Parser;
    use modal_rs::SandboxTunnel;

    #[test]
    fn sandbox_create_accepts_repeatable_port_flags() {
        let cli = Cli::parse_from([
            "agi",
            "sandbox",
            "create",
            "--encrypted-port",
            "9000",
            "--encrypted-port",
            "9001",
            "--unencrypted-port",
            "2022",
            "--h2-port",
            "8443",
            "--h2-port",
            "9443",
        ]);

        let Command::Sandbox(command) = cli.command else {
            panic!("expected sandbox command");
        };
        let SandboxSubcommand::Create(args) = command.command else {
            panic!("expected sandbox create command");
        };

        assert_eq!(args.encrypted_ports, vec![9000, 9001]);
        assert_eq!(args.unencrypted_ports, vec![2022]);
        assert_eq!(args.h2_ports, vec![8443, 9443]);
    }

    #[test]
    fn sandbox_create_uses_defaults_when_port_flags_absent() {
        let cli = Cli::parse_from(["agi", "sandbox", "create"]);

        let Command::Sandbox(command) = cli.command else {
            panic!("expected sandbox command");
        };
        let SandboxSubcommand::Create(args) = command.command else {
            panic!("expected sandbox create command");
        };

        assert!(args.encrypted_ports.is_empty());
        assert!(args.unencrypted_ports.is_empty());
        assert!(args.h2_ports.is_empty());
        assert_eq!(non_empty_ports(args.encrypted_ports), None);
        assert_eq!(non_empty_ports(args.unencrypted_ports), None);
        assert_eq!(non_empty_ports(args.h2_ports), None);
    }

    #[test]
    fn sandbox_create_rejects_out_of_range_ports() {
        let result = Cli::try_parse_from(["agi", "sandbox", "create", "--encrypted-port", "0"]);
        assert!(result.is_err());

        let result =
            Cli::try_parse_from(["agi", "sandbox", "create", "--unencrypted-port", "70000"]);
        assert!(result.is_err());
    }

    #[test]
    fn tunnel_ssh_command_requires_unencrypted_socket() {
        let tunnel = SandboxTunnel {
            container_port: 22,
            host: "tls.modal.test".to_string(),
            port: 443,
            unencrypted_host: Some("tcp.modal.test".to_string()),
            unencrypted_port: Some(20022),
        };
        assert_eq!(
            tunnel_ssh_command(&tunnel).as_deref(),
            Some("ssh -p 20022 root@tcp.modal.test")
        );

        let encrypted_only = SandboxTunnel {
            container_port: 22,
            host: "tls.modal.test".to_string(),
            port: 443,
            unencrypted_host: None,
            unencrypted_port: None,
        };
        assert!(tunnel_ssh_command(&encrypted_only).is_none());
    }

    #[test]
    fn shell_defaults_to_pty_enabled() {
        let cli = Cli::parse_from(["agi", "shell", "sb-123"]);
        let Command::Shell(args) = cli.command else {
            panic!("expected shell command");
        };

        assert_eq!(args.id, "sb-123");
        assert!(args.pty);
        assert!(args.cmd.is_none());
    }

    #[test]
    fn shell_accepts_cmd_and_pty_toggle() {
        let cli = Cli::parse_from([
            "agi",
            "shell",
            "sb-123",
            "--cmd",
            "python -V",
            "--pty",
            "false",
        ]);
        let Command::Shell(args) = cli.command else {
            panic!("expected shell command");
        };

        assert_eq!(args.id, "sb-123");
        assert_eq!(args.cmd.as_deref(), Some("python -V"));
        assert!(!args.pty);
    }
}
