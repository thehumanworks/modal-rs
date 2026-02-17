use std::time::SystemTime;

use agents::{
    codex::{self, CodexCommand, CodexModel, CodexReasoningEffort},
    image::get_or_build_image,
    sandbox::{
        create_or_get_sandbox, get_sandbox_options, list_running_sandboxes,
        terminate_all_sandboxes, terminate_sandbox_by_id,
    },
    volumes::{get_codex_config_volume, get_workdir_volume},
};
use clap::{ArgGroup, Args, Parser, Subcommand, ValueEnum};
use colored::Colorize;
use modal_rs::{App, AppOptions, ModalClient, Sandbox, SecretFromNameOptions};

const DEFAULT_APP_NAME: &str = "agent";
const DEFAULT_ENVIRONMENT: &str = "main";

#[derive(Debug, Parser)]
#[command(name = "agents", version, about = "Manage Codex sandboxes on Modal")]
struct Cli {
    #[arg(long, global = true, default_value = DEFAULT_APP_NAME)]
    app_name: String,
    #[arg(long, global = true, default_value = DEFAULT_ENVIRONMENT)]
    environment: String,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Creates a new Codex sandbox.
    Up(UpArgs),
    /// Lists running sandboxes in the current app.
    List,
    /// Terminates one sandbox by ID or all running sandboxes in the app.
    Down(DownArgs),
    /// Runs `codex exec` in a sandbox.
    Exec(CodexRunArgs),
    /// Runs `codex exec` with streamed output in a sandbox.
    Stream(CodexRunArgs),
}

#[derive(Debug, Args)]
struct UpArgs {
    /// Reuse an existing Modal image.
    #[arg(long, value_name = "IMAGE_ID")]
    image_id: Option<String>,
}

#[derive(Debug, Args)]
#[command(group(
    ArgGroup::new("target")
        .required(true)
        .multiple(false)
        .args(["sandbox_id", "all"])
))]
struct DownArgs {
    /// Sandbox to terminate.
    #[arg(long, value_name = "ID")]
    sandbox_id: Option<String>,
    /// Terminate all running sandboxes in the app.
    #[arg(long)]
    all: bool,
}

#[derive(Debug, Args)]
struct CodexRunArgs {
    /// Sandbox ID to run Codex in.
    #[arg(long, value_name = "ID")]
    sandbox_id: String,
    /// Prompt passed to Codex.
    prompt: String,
    /// Optional developer instructions.
    #[arg(long)]
    developer_instructions: Option<String>,
    /// Codex model.
    #[arg(long, value_enum, default_value_t = CliCodexModel::Gpt53CodexSpark)]
    model: CliCodexModel,
    /// Reasoning effort for the selected model.
    #[arg(long, value_enum, default_value_t = CliCodexReasoningEffort::Xhigh)]
    reasoning_effort: CliCodexReasoningEffort,
    /// Emit JSON output from Codex.
    #[arg(long)]
    output_json: bool,
    /// Continue the last Codex session.
    #[arg(long)]
    continue_last_session: bool,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliCodexModel {
    #[value(name = "gpt-5.3-codex-spark")]
    Gpt53CodexSpark,
    #[value(name = "gpt-5.3-codex")]
    Gpt53,
}

impl From<CliCodexModel> for CodexModel {
    fn from(value: CliCodexModel) -> Self {
        match value {
            CliCodexModel::Gpt53CodexSpark => CodexModel::Gpt53CodexSpark,
            CliCodexModel::Gpt53 => CodexModel::Gpt53,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliCodexReasoningEffort {
    #[value(name = "low")]
    Low,
    #[value(name = "medium")]
    Medium,
    #[value(name = "high")]
    High,
    #[value(name = "xhigh")]
    Xhigh,
}

impl From<CliCodexReasoningEffort> for CodexReasoningEffort {
    fn from(value: CliCodexReasoningEffort) -> Self {
        match value {
            CliCodexReasoningEffort::Low => CodexReasoningEffort::Low,
            CliCodexReasoningEffort::Medium => CodexReasoningEffort::Medium,
            CliCodexReasoningEffort::High => CodexReasoningEffort::High,
            CliCodexReasoningEffort::Xhigh => CodexReasoningEffort::Xhigh,
        }
    }
}

struct CliContext {
    app_name: String,
    environment: String,
}

fn build_codex_command(args: &CodexRunArgs) -> CodexCommand {
    let mut command = CodexCommand::new(args.prompt.clone())
        .with_model(args.model.into())
        .with_reasoning_effort(args.reasoning_effort.into())
        .with_output_json(args.output_json)
        .with_continue_last_session(args.continue_last_session);

    if let Some(developer_instructions) = args.developer_instructions.as_ref() {
        command = command.with_developer_instructions(developer_instructions.clone());
    }

    command
}

async fn get_app(
    client: &mut ModalClient,
    ctx: &CliContext,
    create_if_missing: bool,
) -> anyhow::Result<App> {
    let options = if create_if_missing {
        AppOptions::create_if_missing()
    } else {
        AppOptions::default()
    };
    let app = client
        .apps()
        .from_name(&ctx.app_name, &ctx.environment, options)
        .await?;
    Ok(app)
}

async fn get_sandbox(client: &mut ModalClient, sandbox_id: &str) -> anyhow::Result<Sandbox> {
    let sandbox = client.sandbox().from_id(sandbox_id).await?;
    Ok(sandbox)
}

async fn handle_up(ctx: &CliContext, args: UpArgs) -> anyhow::Result<()> {
    let mut client = ModalClient::connect().await?;
    let app = get_app(&mut client, ctx, true).await?;
    let image_id_from_env = std::env::var("MODAL_IMAGE_ID").ok();
    let image = get_or_build_image(
        &mut client,
        &app,
        args.image_id.as_deref().or(image_id_from_env.as_deref()),
    )
    .await?;
    println!("{} {}", "Using image ID:".cyan().bold(), image.id()?);

    let secrets = vec![
        client
            .secrets()
            .from_name(
                "github",
                &app.environment,
                SecretFromNameOptions::default()
                    .with_required_keys(vec!["GITHUB_TOKEN".to_string()]),
            )
            .await?,
    ];

    let workdir_volume = get_workdir_volume(&mut client, &app).await?;
    let codex_config_volume = get_codex_config_volume(&mut client, &app, true).await?;

    let start_time = SystemTime::now();
    let sandbox = create_or_get_sandbox(
        &mut client,
        None,
        &app,
        &image,
        get_sandbox_options(Some(secrets), &codex_config_volume, Some(&workdir_volume)),
    )
    .await?;
    let elapsed = start_time.elapsed().unwrap_or_default();

    println!(
        "{} {} {}",
        "Sandbox created:".green().bold(),
        sandbox.id().bold(),
        format!("({elapsed:?})").dimmed()
    );
    if let Some(workdir_name) = workdir_volume.name() {
        println!("{} {}", "Workdir volume:".cyan(), workdir_name);
    }

    Ok(())
}

async fn handle_list(ctx: &CliContext) -> anyhow::Result<()> {
    let mut client = ModalClient::connect().await?;
    let app = get_app(&mut client, ctx, false).await?;
    let sandboxes = list_running_sandboxes(&mut client, &app).await?;

    if sandboxes.is_empty() {
        println!("{}", "No running sandboxes found.".yellow());
        return Ok(());
    }

    println!(
        "{} {}",
        "Running sandboxes:".cyan().bold(),
        sandboxes.len().to_string().bold()
    );
    for sandbox in sandboxes {
        let name = sandbox.name.unwrap_or_else(|| "-".to_string());
        println!(
            "- {} name={} created_at={:.3}",
            sandbox.id.green(),
            name,
            sandbox.created_at
        );
    }

    Ok(())
}

async fn handle_down(ctx: &CliContext, args: DownArgs) -> anyhow::Result<()> {
    let mut client = ModalClient::connect().await?;

    if args.all {
        let app = get_app(&mut client, ctx, false).await?;
        let sandbox_ids = terminate_all_sandboxes(&mut client, &app).await?;
        if sandbox_ids.is_empty() {
            println!("{}", "No running sandboxes to terminate.".yellow());
            return Ok(());
        }

        println!(
            "{} {}",
            "Terminated sandboxes:".green().bold(),
            sandbox_ids.len()
        );
        for sandbox_id in sandbox_ids {
            println!("- {}", sandbox_id);
        }
        return Ok(());
    }

    if let Some(sandbox_id) = args.sandbox_id {
        terminate_sandbox_by_id(&mut client, &sandbox_id).await?;
        println!("{} {}", "Terminated sandbox:".green().bold(), sandbox_id);
        return Ok(());
    }

    Err(anyhow::anyhow!(
        "Either --sandbox-id <ID> or --all must be provided."
    ))
}

async fn handle_exec(args: CodexRunArgs) -> anyhow::Result<()> {
    let mut client = ModalClient::connect().await?;
    let sandbox = get_sandbox(&mut client, &args.sandbox_id).await?;
    let command = build_codex_command(&args);
    let exit_status = codex::exec_to_stdio(&mut client, &sandbox, &command).await?;

    if !exit_status.is_success() {
        return Err(anyhow::anyhow!("codex exec failed: {:?}", exit_status));
    }

    println!("{}", "Codex exec completed successfully.".green());
    Ok(())
}

async fn handle_stream(args: CodexRunArgs) -> anyhow::Result<()> {
    let mut client = ModalClient::connect().await?;
    let sandbox = get_sandbox(&mut client, &args.sandbox_id).await?;
    let command = build_codex_command(&args);
    let exit_status = codex::stream_to_stdio(&mut client, &sandbox, &command).await?;

    if !exit_status.is_success() {
        return Err(anyhow::anyhow!("codex stream failed: {:?}", exit_status));
    }

    println!("{}", "Codex stream completed successfully.".green());
    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let _guard = modal_rs::enable_output();
    let ctx = CliContext {
        app_name: cli.app_name,
        environment: cli.environment,
    };

    match cli.command {
        Command::Up(args) => handle_up(&ctx, args).await,
        Command::List => handle_list(&ctx).await,
        Command::Down(args) => handle_down(&ctx, args).await,
        Command::Exec(args) => handle_exec(args).await,
        Command::Stream(args) => handle_stream(args).await,
    }
}
