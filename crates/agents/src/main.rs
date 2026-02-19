use std::{collections::HashMap, process::Command as ProcessCommand, time::SystemTime};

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
use modal_rs::{
    App, AppOptions, ModalClient, Sandbox, SandboxExecOptions, Secret, SecretFromMapOptions,
    SecretFromNameOptions,
};

const DEFAULT_APP_NAME: &str = "agent";
const DEFAULT_ENVIRONMENT: &str = "main";
const SANDBOX_GIT_SETUP_SCRIPT: &str = r#"set -euo pipefail
if [ -n "${AGENTS_GIT_USER_NAME:-}" ]; then
  git config --global user.name "${AGENTS_GIT_USER_NAME}"
fi
if [ -n "${AGENTS_GIT_USER_EMAIL:-}" ]; then
  git config --global user.email "${AGENTS_GIT_USER_EMAIL}"
fi
if [ -n "${GITHUB_TOKEN:-}" ]; then
  if ! gh auth status --hostname github.com >/dev/null 2>&1; then
    printf '%s' "${GITHUB_TOKEN}" | gh auth login --hostname github.com --with-token
  fi
  gh auth setup-git --hostname github.com
fi
"#;
const SANDBOX_REPO_CLONE_SCRIPT: &str = r#"set -euo pipefail
if [ -z "${AGENTS_REPO_URL:-}" ]; then
  exit 0
fi
repo_dir="/workspace/${AGENTS_REPO_DIR}"
if [ -e "${repo_dir}" ] && [ ! -d "${repo_dir}" ]; then
  echo "Target path ${repo_dir} exists and is not a directory." >&2
  exit 1
fi
if [ -d "${repo_dir}/.git" ]; then
  echo "Repository already exists at ${repo_dir}; skipping clone."
  exit 0
fi
if [ -d "${repo_dir}" ] && [ -n "$(ls -A "${repo_dir}")" ]; then
  echo "Target directory ${repo_dir} is not empty." >&2
  exit 1
fi
if [ -n "${AGENTS_REPO_BRANCH:-}" ]; then
  git clone --single-branch --branch "${AGENTS_REPO_BRANCH}" "${AGENTS_REPO_URL}" "${repo_dir}"
else
  git clone "${AGENTS_REPO_URL}" "${repo_dir}"
fi
"#;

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
    /// Git repository to clone into the workdir volume.
    #[arg(long, value_name = "REPO")]
    repo: Option<String>,
    /// Git branch to clone. Defaults to the repository's default branch.
    #[arg(long, value_name = "BRANCH", requires = "repo")]
    branch: Option<String>,
    /// Override GitHub token. By default, the Modal secret named `github` is used.
    #[arg(long, value_name = "TOKEN")]
    github_token: Option<String>,
    /// Name used for both the workdir volume and sandbox name.
    #[arg(long, value_name = "NAME")]
    name: Option<String>,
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

#[derive(Debug)]
struct GitIdentity {
    name: String,
    email: String,
}

#[derive(Debug)]
struct UpConfig {
    sandbox_name: Option<String>,
    repo: Option<String>,
    branch: Option<String>,
    repo_dir: Option<String>,
    sandbox_env: HashMap<String, String>,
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

fn normalize_optional_cli_value(value: Option<&str>, flag: &str) -> anyhow::Result<Option<String>> {
    let Some(raw_value) = value else {
        return Ok(None);
    };

    let trimmed = raw_value.trim();
    if trimmed.is_empty() {
        return Err(anyhow::anyhow!("{flag} cannot be empty"));
    }

    Ok(Some(trimmed.to_string()))
}

fn read_local_git_config_value(key: &str) -> Option<String> {
    let output = ProcessCommand::new("git")
        .args(["config", "--global", key])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if value.is_empty() { None } else { Some(value) }
}

fn local_git_identity() -> GitIdentity {
    let name = read_local_git_config_value("user.name")
        .or_else(|| std::env::var("GIT_AUTHOR_NAME").ok())
        .or_else(|| std::env::var("USER").ok())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "Modal Agent".to_string());
    let email = read_local_git_config_value("user.email")
        .or_else(|| std::env::var("GIT_AUTHOR_EMAIL").ok())
        .or_else(|| std::env::var("EMAIL").ok())
        .or_else(|| {
            std::env::var("USER")
                .ok()
                .filter(|value| !value.trim().is_empty())
                .map(|user| format!("{user}@users.noreply.github.com"))
        })
        .unwrap_or_else(|| "modal-agent@users.noreply.github.com".to_string());

    GitIdentity { name, email }
}

fn repo_dir_from_repo(repo: &str) -> anyhow::Result<String> {
    let trimmed_repo = repo.trim().trim_end_matches('/');
    let tail = trimmed_repo
        .rsplit(['/', ':'])
        .next()
        .unwrap_or_default()
        .trim_end_matches(".git");

    if tail.is_empty() || tail == "." || tail == ".." {
        return Err(anyhow::anyhow!(
            "Could not derive repository directory from `--repo {repo}`"
        ));
    }
    if tail.contains('/') || tail.contains('\\') {
        return Err(anyhow::anyhow!(
            "Derived repository directory `{tail}` from `--repo {repo}` is invalid"
        ));
    }

    Ok(tail.to_string())
}

fn build_up_config(args: &UpArgs) -> anyhow::Result<UpConfig> {
    let sandbox_name = normalize_optional_cli_value(args.name.as_deref(), "--name")?;
    let repo = normalize_optional_cli_value(args.repo.as_deref(), "--repo")?;
    let branch = normalize_optional_cli_value(args.branch.as_deref(), "--branch")?;

    if branch.is_some() && repo.is_none() {
        return Err(anyhow::anyhow!("--branch requires --repo"));
    }

    let git_identity = local_git_identity();
    let mut sandbox_env = HashMap::from_iter(vec![
        ("AGENTS_GIT_USER_NAME".to_string(), git_identity.name),
        ("AGENTS_GIT_USER_EMAIL".to_string(), git_identity.email),
    ]);

    let repo_dir = if let Some(repo) = repo.as_ref() {
        let repo_dir = repo_dir_from_repo(repo)?;
        sandbox_env.insert("AGENTS_REPO_URL".to_string(), repo.clone());
        sandbox_env.insert("AGENTS_REPO_DIR".to_string(), repo_dir.clone());
        if let Some(branch) = branch.as_ref() {
            sandbox_env.insert("AGENTS_REPO_BRANCH".to_string(), branch.clone());
        }
        Some(repo_dir)
    } else {
        None
    };

    Ok(UpConfig {
        sandbox_name,
        repo,
        branch,
        repo_dir,
        sandbox_env,
    })
}

async fn resolve_github_secret(
    client: &mut ModalClient,
    app: &App,
    github_token_override: Option<&str>,
) -> anyhow::Result<Secret> {
    if let Some(token_override) = github_token_override {
        let token = token_override.trim();
        if token.is_empty() {
            return Err(anyhow::anyhow!("--github-token cannot be empty"));
        }

        let secret = client
            .secrets()
            .from_map(
                HashMap::from_iter(vec![("GITHUB_TOKEN".to_string(), token.to_string())]),
                &app.environment,
                SecretFromMapOptions::default(),
            )
            .await?;
        return Ok(secret);
    }

    let secret = client
        .secrets()
        .from_name(
            "github",
            &app.environment,
            SecretFromNameOptions::default().with_required_keys(vec!["GITHUB_TOKEN".to_string()]),
        )
        .await
        .map_err(|err| {
            anyhow::anyhow!(
                "Unable to resolve Modal secret `github` with `GITHUB_TOKEN`; use --github-token to override: {err}"
            )
        })?;
    Ok(secret)
}

fn decode_exec_output(output: Option<Vec<u8>>) -> String {
    let Some(output) = output else {
        return String::new();
    };
    String::from_utf8_lossy(&output).trim().to_string()
}

async fn run_sandbox_shell_script(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    script: &str,
    operation: &str,
) -> anyhow::Result<()> {
    let result = sandbox
        .exec(
            client,
            SandboxExecOptions::new(vec!["bash", "-lc", script]).with_workdir("/workspace"),
        )
        .await?;

    if result.exit_status.is_success() {
        return Ok(());
    }

    let stdout = decode_exec_output(result.stdout);
    let stderr = decode_exec_output(result.stderr);
    Err(anyhow::anyhow!(
        "{operation} failed with status {:?}\nstdout:\n{}\nstderr:\n{}",
        result.exit_status,
        stdout,
        stderr
    ))
}

async fn bootstrap_sandbox_git(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    should_clone_repo: bool,
) -> anyhow::Result<()> {
    run_sandbox_shell_script(
        client,
        sandbox,
        SANDBOX_GIT_SETUP_SCRIPT,
        "git/gh bootstrap",
    )
    .await?;

    if should_clone_repo {
        run_sandbox_shell_script(
            client,
            sandbox,
            SANDBOX_REPO_CLONE_SCRIPT,
            "repository clone",
        )
        .await?;
    }

    Ok(())
}

async fn handle_up(ctx: &CliContext, args: UpArgs) -> anyhow::Result<()> {
    let up_config = build_up_config(&args)?;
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

    let github_secret =
        resolve_github_secret(&mut client, &app, args.github_token.as_deref()).await?;
    let secrets = vec![github_secret];

    let workdir_volume =
        get_workdir_volume(&mut client, &app, up_config.sandbox_name.as_deref()).await?;
    let codex_config_volume = get_codex_config_volume(&mut client, &app, true).await?;

    let start_time = SystemTime::now();
    let sandbox = create_or_get_sandbox(
        &mut client,
        None,
        &app,
        &image,
        get_sandbox_options(
            Some(secrets),
            &codex_config_volume,
            Some(&workdir_volume),
            up_config.sandbox_env.clone(),
            up_config.sandbox_name.as_deref(),
        ),
    )
    .await?;

    bootstrap_sandbox_git(&mut client, &sandbox, up_config.repo.is_some()).await?;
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
    if let Some(sandbox_name) = up_config.sandbox_name.as_ref() {
        println!("{} {}", "Sandbox name:".cyan(), sandbox_name);
    }
    if let Some(repo) = up_config.repo.as_ref() {
        let repo_dir = up_config.repo_dir.as_deref().unwrap_or_default();
        let branch = up_config.branch.as_deref().unwrap_or("<default>");
        println!("{} {}", "Repo cloned:".cyan(), repo);
        println!("{} {}", "Repo branch:".cyan(), branch);
        println!("{} /workspace/{}", "Repo path:".cyan(), repo_dir);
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
