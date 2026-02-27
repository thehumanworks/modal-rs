use std::io::IsTerminal;

use anyhow::{Context, anyhow};
use clap::{ArgGroup, Args, Parser, Subcommand, ValueEnum};
use colored::Colorize;
use modal_rs::{App, AppOptions, ModalClient};

use crate::image::{ImageService, ManagedImageKind};
use crate::sandbox::{SandboxKind, SandboxService};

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
}

#[derive(Debug, Args)]
struct SandboxCreateArgs {
    #[arg(long, value_enum, default_value_t = ImageKindArg::Codex)]
    image: ImageKindArg,
    #[arg(long)]
    name: Option<String>,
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
                    .create_sandbox(app, &image, sandbox_kind, args.name.as_deref())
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
    }
}

fn command_requires_app_create(command: &Command) -> bool {
    match command {
        Command::Image(image_command) => matches!(image_command.command, ImageSubcommand::Build(_)),
        Command::Sandbox(sandbox_command) => {
            matches!(sandbox_command.command, SandboxSubcommand::Create(_))
        }
    }
}
