use std::{
    collections::{HashMap, HashSet},
    process::Command as ProcessCommand,
    time::SystemTime,
};

use agents::{
    codex::{self, CodexCommand, CodexModel, CodexReasoningEffort},
    image::get_or_build_image,
    sandbox::{
        create_or_get_sandbox, get_sandbox_options, list_running_sandboxes, terminate_sandbox_by_id,
    },
    volumes::{
        delete_workdir_volume, get_codex_config_volume, get_workdir_volume,
        mark_workdir_volume_owned, workdir_volume_has_owner_marker,
    },
};
use clap::{ArgGroup, Args, Parser, Subcommand, ValueEnum};
use colored::Colorize;
use modal_rs::{
    App, AppOptions, Error as ModalError, ModalClient, Sandbox, SandboxExecOptions, SandboxInfo,
    Secret, SecretFromMapOptions, SecretFromNameOptions,
};

const DEFAULT_APP_NAME: &str = "agent";
const DEFAULT_ENVIRONMENT: &str = "main";
const MANAGED_WORKDIR_VOLUME_PREFIX: &str = "agent-";
const SANDBOX_GIT_IDENTITY_SETUP_SCRIPT: &str = r#"set -euo pipefail
if ! command -v git >/dev/null 2>&1; then
  echo "git is not installed; skipping git identity setup."
  exit 0
fi
if [ -n "${AGENTS_GIT_USER_NAME:-}" ]; then
  git config --global user.name "${AGENTS_GIT_USER_NAME}"
fi
if [ -n "${AGENTS_GIT_USER_EMAIL:-}" ]; then
  git config --global user.email "${AGENTS_GIT_USER_EMAIL}"
fi
"#;
const SANDBOX_ASYNC_REPO_BOOTSTRAP_SCRIPT: &str = r#"set -euo pipefail
if [ -z "${AGENTS_REPO_SLUG:-}" ]; then
  exit 0
fi

state_dir="/workspace/.agents/bootstrap"
mkdir -p "${state_dir}"
run_id="$(date +%s)-${AGENTS_REPO_DIR}-${RANDOM}"
worker_script="${state_dir}/${run_id}.sh"
log_path="${state_dir}/${run_id}.log"
status_path="${state_dir}/${run_id}.status"

cat > "${worker_script}" <<'EOF'
set -euo pipefail
status_path="${AGENTS_BOOTSTRAP_STATUS_PATH:?status path missing}"

if {
  if [ -n "${AGENTS_GIT_USER_NAME:-}" ]; then
    git config --global user.name "${AGENTS_GIT_USER_NAME}"
  fi
  if [ -n "${AGENTS_GIT_USER_EMAIL:-}" ]; then
    git config --global user.email "${AGENTS_GIT_USER_EMAIL}"
  fi
  if [ -n "${GITHUB_TOKEN:-}" ] && command -v gh >/dev/null 2>&1; then
    if ! gh auth status --hostname github.com >/dev/null 2>&1; then
      printf '%s' "${GITHUB_TOKEN}" | gh auth login --hostname github.com --with-token
    fi
    gh auth setup-git --hostname github.com
  fi

  repo_dir="/workspace/${AGENTS_REPO_DIR}"
  if [ -e "${repo_dir}" ] && [ ! -d "${repo_dir}" ]; then
    echo "Target path ${repo_dir} exists and is not a directory." >&2
    false
  elif [ -d "${repo_dir}/.git" ]; then
    echo "Repository already exists at ${repo_dir}; skipping clone."
    true
  elif [ -d "${repo_dir}" ] && [ -n "$(ls -A "${repo_dir}")" ]; then
    echo "Target directory ${repo_dir} is not empty." >&2
    false
  elif command -v gh >/dev/null 2>&1; then
    if [ -n "${AGENTS_REPO_BRANCH:-}" ]; then
      gh repo clone "${AGENTS_REPO_SLUG}" "${repo_dir}" -- --single-branch --branch "${AGENTS_REPO_BRANCH}" \
        || git clone --single-branch --branch "${AGENTS_REPO_BRANCH}" "${AGENTS_REPO_URL}" "${repo_dir}"
    else
      gh repo clone "${AGENTS_REPO_SLUG}" "${repo_dir}" \
        || git clone "${AGENTS_REPO_URL}" "${repo_dir}"
    fi
  else
    if [ -n "${AGENTS_REPO_BRANCH:-}" ]; then
      git clone --single-branch --branch "${AGENTS_REPO_BRANCH}" "${AGENTS_REPO_URL}" "${repo_dir}"
    else
      git clone "${AGENTS_REPO_URL}" "${repo_dir}"
    fi
  fi
}; then
  printf 'success\n' > "${status_path}"
else
  printf 'failed\n' > "${status_path}"
  exit 1
fi
EOF

chmod 700 "${worker_script}"
printf 'running\n' > "${status_path}"
AGENTS_BOOTSTRAP_STATUS_PATH="${status_path}" nohup bash "${worker_script}" > "${log_path}" 2>&1 < /dev/null &
pid="$!"

printf 'run_id=%s\n' "${run_id}"
printf 'pid=%s\n' "${pid}"
printf 'log_path=%s\n' "${log_path}"
printf 'status_path=%s\n' "${status_path}"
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
    /// GitHub repository to clone into the workdir volume (<owner>/<repo>).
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
    /// Delete workdir volume(s) that match sandbox name(s) after termination.
    #[arg(long)]
    delete_workdir_volume: bool,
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
    repo_slug: Option<String>,
    branch: Option<String>,
    repo_dir: Option<String>,
    sandbox_env: HashMap<String, String>,
}

#[derive(Debug, Clone)]
struct AsyncRepoCloneLaunch {
    run_id: String,
    pid: String,
    log_path: String,
    status_path: String,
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

fn normalize_repo_slug_component(component: &str, flag: &str) -> anyhow::Result<String> {
    let trimmed = component.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('\\')
        || trimmed.chars().any(char::is_whitespace)
    {
        return Err(anyhow::anyhow!(
            "{flag} expects --repo in <owner>/<repo> form"
        ));
    }
    Ok(trimmed.to_string())
}

fn normalize_repo_slug(repo: &str) -> anyhow::Result<String> {
    let trimmed_repo = repo.trim().trim_end_matches('/');
    if trimmed_repo.is_empty()
        || trimmed_repo.contains("://")
        || trimmed_repo.starts_with("git@")
        || trimmed_repo.contains(':')
    {
        return Err(anyhow::anyhow!(
            "--repo expects <owner>/<repo> (for example openai/codex)"
        ));
    }

    let mut parts = trimmed_repo.split('/');
    let owner = parts.next().unwrap_or_default();
    let repo_name = parts.next().unwrap_or_default().trim_end_matches(".git");
    if parts.next().is_some() {
        return Err(anyhow::anyhow!(
            "--repo expects exactly one `/` separator (<owner>/<repo>)"
        ));
    }

    let owner = normalize_repo_slug_component(owner, "--repo")?;
    let repo_name = normalize_repo_slug_component(repo_name, "--repo")?;
    Ok(format!("{owner}/{repo_name}"))
}

fn repo_dir_from_slug(slug: &str) -> anyhow::Result<String> {
    let (_, repo_name) = slug
        .split_once('/')
        .ok_or_else(|| anyhow::anyhow!("--repo expects <owner>/<repo>"))?;
    let repo_dir = normalize_repo_slug_component(repo_name, "--repo")?;
    Ok(repo_dir)
}

fn repo_clone_url_from_slug(slug: &str) -> String {
    format!("https://github.com/{slug}.git")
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

    let repo_slug = if let Some(repo) = repo.as_ref() {
        Some(normalize_repo_slug(repo)?)
    } else {
        None
    };

    let repo_dir = if let Some(repo_slug) = repo_slug.as_ref() {
        let repo_dir = repo_dir_from_slug(repo_slug)?;
        sandbox_env.insert("AGENTS_REPO_SLUG".to_string(), repo_slug.clone());
        sandbox_env.insert(
            "AGENTS_REPO_URL".to_string(),
            repo_clone_url_from_slug(repo_slug),
        );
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
        repo_slug,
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

fn is_missing_default_github_secret_error(err: &ModalError) -> bool {
    match err {
        ModalError::Status(status) => matches!(
            status.code(),
            tonic::Code::NotFound | tonic::Code::FailedPrecondition
        ),
        _ => false,
    }
}

async fn try_resolve_default_github_secret(
    client: &mut ModalClient,
    app: &App,
) -> anyhow::Result<Option<Secret>> {
    let request = client
        .secrets()
        .from_name(
            "github",
            &app.environment,
            SecretFromNameOptions::default().with_required_keys(vec!["GITHUB_TOKEN".to_string()]),
        )
        .await;

    match request {
        Ok(secret) => Ok(Some(secret)),
        Err(err) if is_missing_default_github_secret_error(&err) => Ok(None),
        Err(err) => Err(anyhow::anyhow!(
            "Unable to resolve Modal secret `github` with `GITHUB_TOKEN`; use --github-token to override: {err}"
        )),
    }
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
) -> anyhow::Result<String> {
    let result = sandbox
        .exec(
            client,
            SandboxExecOptions::new(vec!["bash", "-lc", script]).with_workdir("/workspace"),
        )
        .await?;

    let stdout = decode_exec_output(result.stdout);
    if result.exit_status.is_success() {
        return Ok(stdout);
    }

    let stderr = decode_exec_output(result.stderr);
    Err(anyhow::anyhow!(
        "{operation} failed with status {:?}\nstdout:\n{}\nstderr:\n{}",
        result.exit_status,
        stdout,
        stderr
    ))
}

fn parse_bootstrap_output_value(output: &str, key: &str) -> anyhow::Result<String> {
    output
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{key}=")))
        .map(std::string::ToString::to_string)
        .ok_or_else(|| anyhow::anyhow!("missing `{key}` in bootstrap output: {output}"))
}

fn parse_async_repo_clone_launch(output: &str) -> anyhow::Result<AsyncRepoCloneLaunch> {
    Ok(AsyncRepoCloneLaunch {
        run_id: parse_bootstrap_output_value(output, "run_id")?,
        pid: parse_bootstrap_output_value(output, "pid")?,
        log_path: parse_bootstrap_output_value(output, "log_path")?,
        status_path: parse_bootstrap_output_value(output, "status_path")?,
    })
}

fn workdir_volume_name_from_sandbox_name(name: Option<&str>) -> Option<String> {
    let name = name?.trim();
    if name.is_empty() {
        return None;
    }
    Some(name.to_string())
}

fn unique_workdir_volume_names(sandboxes: &[SandboxInfo]) -> Vec<String> {
    let mut names = HashSet::new();
    for sandbox in sandboxes {
        if let Some(name) = workdir_volume_name_from_sandbox_name(sandbox.name.as_deref()) {
            names.insert(name);
        }
    }

    let mut names = names.into_iter().collect::<Vec<_>>();
    names.sort();
    names
}

fn workdir_volume_name_for_sandbox_id(
    sandboxes: &[SandboxInfo],
    sandbox_id: &str,
) -> Option<String> {
    sandboxes
        .iter()
        .find(|sandbox| sandbox.id == sandbox_id)
        .and_then(|sandbox| workdir_volume_name_from_sandbox_name(sandbox.name.as_deref()))
}

fn is_managed_workdir_volume_name(volume_name: &str) -> bool {
    let Some(uuid_suffix) = volume_name.strip_prefix(MANAGED_WORKDIR_VOLUME_PREFIX) else {
        return false;
    };
    uuid::Uuid::parse_str(uuid_suffix).is_ok()
}

fn split_managed_workdir_volume_names(volume_names: Vec<String>) -> (Vec<String>, Vec<String>) {
    let mut managed = Vec::new();
    let mut unmanaged = Vec::new();
    for volume_name in volume_names {
        if is_managed_workdir_volume_name(&volume_name) {
            managed.push(volume_name);
        } else {
            unmanaged.push(volume_name);
        }
    }
    (managed, unmanaged)
}

fn workdir_volume_shared_with_other_sandboxes(
    sandboxes: &[SandboxInfo],
    sandbox_id: &str,
    volume_name: &str,
) -> bool {
    sandboxes.iter().any(|sandbox| {
        sandbox.id != sandbox_id
            && workdir_volume_name_from_sandbox_name(sandbox.name.as_deref()).as_deref()
                == Some(volume_name)
    })
}

async fn launch_async_repo_clone(
    client: &mut ModalClient,
    sandbox: &Sandbox,
) -> anyhow::Result<AsyncRepoCloneLaunch> {
    let output = run_sandbox_shell_script(
        client,
        sandbox,
        SANDBOX_ASYNC_REPO_BOOTSTRAP_SCRIPT,
        "repository clone launch",
    )
    .await?;
    parse_async_repo_clone_launch(&output)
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

    let secrets = if args.github_token.is_some() {
        Some(vec![
            resolve_github_secret(&mut client, &app, args.github_token.as_deref()).await?,
        ])
    } else if up_config.repo_slug.is_some() {
        match try_resolve_default_github_secret(&mut client, &app).await? {
            Some(secret) => Some(vec![secret]),
            None => {
                println!(
                    "{} {}",
                    "Warning:".yellow().bold(),
                    "GitHub secret `github` with key `GITHUB_TOKEN` not found; attempting unauthenticated clone"
                        .yellow()
                );
                None
            }
        }
    } else {
        None
    };

    let workdir_volume =
        get_workdir_volume(&mut client, &app, up_config.sandbox_name.as_deref()).await?;
    let managed_for_cleanup = up_config.sandbox_name.is_none();
    mark_workdir_volume_owned(
        &mut client,
        &workdir_volume,
        &ctx.app_name,
        &ctx.environment,
        managed_for_cleanup,
    )
    .await?;
    let codex_config_volume = get_codex_config_volume(&mut client, &app, true).await?;
    let resolved_sandbox_name = up_config
        .sandbox_name
        .clone()
        .or_else(|| workdir_volume.name().map(std::string::ToString::to_string));

    let start_time = SystemTime::now();
    let sandbox = create_or_get_sandbox(
        &mut client,
        None,
        &app,
        &image,
        get_sandbox_options(
            secrets,
            &codex_config_volume,
            Some(&workdir_volume),
            up_config.sandbox_env.clone(),
            resolved_sandbox_name.as_deref(),
        ),
    )
    .await?;
    run_sandbox_shell_script(
        &mut client,
        &sandbox,
        SANDBOX_GIT_IDENTITY_SETUP_SCRIPT,
        "git identity bootstrap",
    )
    .await?;

    let async_clone_launch = if up_config.repo_slug.is_some() {
        Some(launch_async_repo_clone(&mut client, &sandbox).await?)
    } else {
        None
    };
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
    if let Some(sandbox_name) = resolved_sandbox_name.as_ref() {
        println!("{} {}", "Sandbox name:".cyan(), sandbox_name);
    }
    println!("{} {}", "App:".cyan(), ctx.app_name.as_str());
    println!("{} {}", "Environment:".cyan(), ctx.environment.as_str());
    if let Some(repo) = up_config.repo_slug.as_ref() {
        let repo_dir = up_config.repo_dir.as_deref().unwrap_or_default();
        let branch = up_config.branch.as_deref().unwrap_or("<default>");
        println!("{} {}", "Repo clone queued:".cyan(), repo);
        println!("{} {}", "Repo branch:".cyan(), branch);
        println!("{} /workspace/{}", "Repo path:".cyan(), repo_dir);
        println!("{} {}", "Repo URL:".cyan(), repo_clone_url_from_slug(repo));
    }
    if let Some(async_clone_launch) = async_clone_launch {
        println!("{} {}", "Clone run ID:".cyan(), async_clone_launch.run_id);
        println!("{} {}", "Clone PID:".cyan(), async_clone_launch.pid);
        println!(
            "{} {}",
            "Clone log path:".cyan(),
            async_clone_launch.log_path
        );
        println!(
            "{} {}",
            "Clone status path:".cyan(),
            async_clone_launch.status_path
        );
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
    let app = if args.all || args.delete_workdir_volume {
        Some(get_app(&mut client, ctx, false).await?)
    } else {
        None
    };

    if args.all {
        let app = app
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("app context is required for --all"))?;
        let sandboxes = list_running_sandboxes(&mut client, app).await?;
        if sandboxes.is_empty() {
            println!("{}", "No running sandboxes to terminate.".yellow());
            return Ok(());
        }

        let unnamed_count = sandboxes
            .iter()
            .filter(|sandbox| {
                workdir_volume_name_from_sandbox_name(sandbox.name.as_deref()).is_none()
            })
            .count();
        let (workdir_volume_names, unmanaged_workdir_volume_names) = if args.delete_workdir_volume {
            split_managed_workdir_volume_names(unique_workdir_volume_names(&sandboxes))
        } else {
            (Vec::new(), Vec::new())
        };

        let mut sandbox_ids = Vec::with_capacity(sandboxes.len());
        for sandbox in sandboxes {
            terminate_sandbox_by_id(&mut client, &sandbox.id).await?;
            sandbox_ids.push(sandbox.id);
        }

        println!(
            "{} {}",
            "Terminated sandboxes:".green().bold(),
            sandbox_ids.len()
        );
        for sandbox_id in sandbox_ids {
            println!("- {}", sandbox_id);
        }

        if args.delete_workdir_volume {
            if workdir_volume_names.is_empty() {
                println!(
                    "{}",
                    "No named workdir volumes found for the terminated sandboxes.".yellow()
                );
            } else {
                let mut deleted_workdir_volume_names = Vec::new();
                let mut unowned_workdir_volume_names = Vec::new();
                for volume_name in &workdir_volume_names {
                    if workdir_volume_has_owner_marker(
                        &mut client,
                        &ctx.app_name,
                        &ctx.environment,
                        volume_name,
                        true,
                    )
                    .await?
                    {
                        delete_workdir_volume(&mut client, &ctx.environment, volume_name).await?;
                        deleted_workdir_volume_names.push(volume_name.clone());
                    } else {
                        unowned_workdir_volume_names.push(volume_name.clone());
                    }
                }

                if deleted_workdir_volume_names.is_empty() {
                    println!(
                        "{}",
                        "No owned workdir volumes were eligible for deletion.".yellow()
                    );
                } else {
                    println!(
                        "{} {}",
                        "Deleted workdir volumes:".green().bold(),
                        deleted_workdir_volume_names.len()
                    );
                    for volume_name in deleted_workdir_volume_names {
                        println!("- {}", volume_name);
                    }
                }

                if !unowned_workdir_volume_names.is_empty() {
                    println!(
                        "{} {}",
                        "Skipped unowned workdir volumes (missing ownership marker):".yellow(),
                        unowned_workdir_volume_names.len()
                    );
                    for volume_name in unowned_workdir_volume_names {
                        println!("- {}", volume_name);
                    }
                }
            }

            if !unmanaged_workdir_volume_names.is_empty() {
                println!(
                    "{} {}",
                    "Skipped unmanaged volume names:".yellow(),
                    unmanaged_workdir_volume_names.len()
                );
                for volume_name in unmanaged_workdir_volume_names {
                    println!("- {}", volume_name);
                }
            }

            if unnamed_count > 0 {
                println!(
                    "{} {}",
                    "Skipped unnamed sandbox volumes:".yellow(),
                    unnamed_count
                );
            }
        }
        return Ok(());
    }

    if let Some(sandbox_id) = args.sandbox_id {
        let (workdir_volume_name, workdir_volume_unmanaged, workdir_volume_shared) = if args
            .delete_workdir_volume
        {
            let app = app.as_ref().ok_or_else(|| {
                anyhow::anyhow!("app context is required when deleting workdir volumes")
            })?;
            let sandboxes = list_running_sandboxes(&mut client, app).await?;
            let workdir_volume_name = workdir_volume_name_for_sandbox_id(&sandboxes, &sandbox_id);
            let workdir_volume_unmanaged = workdir_volume_name
                .as_deref()
                .map(|name| !is_managed_workdir_volume_name(name))
                .unwrap_or(false);
            let workdir_volume_shared = workdir_volume_name
                .as_deref()
                .map(|name| {
                    workdir_volume_shared_with_other_sandboxes(&sandboxes, &sandbox_id, name)
                })
                .unwrap_or(false);
            (
                workdir_volume_name,
                workdir_volume_unmanaged,
                workdir_volume_shared,
            )
        } else {
            (None, false, false)
        };

        terminate_sandbox_by_id(&mut client, &sandbox_id).await?;
        println!("{} {}", "Terminated sandbox:".green().bold(), sandbox_id);

        if args.delete_workdir_volume {
            if let Some(volume_name) = workdir_volume_name.as_ref() {
                if workdir_volume_unmanaged {
                    println!(
                        "{} {}",
                        "Skipped unmanaged workdir volume:".yellow(),
                        volume_name
                    );
                } else if workdir_volume_shared {
                    println!(
                        "{} {}",
                        "Skipped shared workdir volume still used by another sandbox:".yellow(),
                        volume_name
                    );
                } else if !workdir_volume_has_owner_marker(
                    &mut client,
                    &ctx.app_name,
                    &ctx.environment,
                    volume_name,
                    true,
                )
                .await?
                {
                    println!(
                        "{} {}",
                        "Skipped unowned workdir volume (missing ownership marker):".yellow(),
                        volume_name
                    );
                } else {
                    delete_workdir_volume(&mut client, &ctx.environment, volume_name).await?;
                    println!(
                        "{} {}",
                        "Deleted workdir volume:".green().bold(),
                        volume_name
                    );
                }
            } else {
                println!(
                    "{}",
                    "No sandbox name found; skipped workdir volume deletion.".yellow()
                );
            }
        }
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

#[cfg(test)]
mod tests {
    use super::{
        CliCodexModel, CliCodexReasoningEffort, CodexRunArgs, DownArgs,
        SANDBOX_ASYNC_REPO_BOOTSTRAP_SCRIPT, UpArgs, build_codex_command, build_up_config,
        normalize_repo_slug, repo_clone_url_from_slug, split_managed_workdir_volume_names,
        unique_workdir_volume_names, workdir_volume_name_for_sandbox_id,
        workdir_volume_shared_with_other_sandboxes,
    };
    use modal_rs::SandboxInfo;

    fn async_worker_script_body() -> &'static str {
        SANDBOX_ASYNC_REPO_BOOTSTRAP_SCRIPT
            .split("cat > \"${worker_script}\" <<'EOF'\n")
            .nth(1)
            .and_then(|tail| tail.split("\nEOF\n").next())
            .expect("worker script body")
    }

    fn sandbox_info(id: &str, name: Option<&str>) -> SandboxInfo {
        SandboxInfo {
            id: id.to_string(),
            name: name.map(std::string::ToString::to_string),
            created_at: 0.0,
            task_info: None,
            app_id: None,
            image_id: None,
            timeout_secs: None,
            idle_timeout_secs: None,
        }
    }

    #[test]
    fn normalize_repo_slug_accepts_owner_repo() {
        let slug = normalize_repo_slug("openai/codex").unwrap();
        assert_eq!(slug, "openai/codex");
    }

    #[test]
    fn normalize_repo_slug_strips_suffixes() {
        let slug = normalize_repo_slug("openai/codex.git/").unwrap();
        assert_eq!(slug, "openai/codex");
    }

    #[test]
    fn normalize_repo_slug_rejects_url_inputs() {
        let err = normalize_repo_slug("https://github.com/openai/codex.git").unwrap_err();
        assert!(err.to_string().contains("--repo expects <owner>/<repo>"));
    }

    #[test]
    fn repo_clone_url_from_slug_builds_https_url() {
        assert_eq!(
            repo_clone_url_from_slug("openai/codex"),
            "https://github.com/openai/codex.git"
        );
    }

    #[test]
    fn async_worker_script_updates_status_without_early_exit() {
        let worker_script = async_worker_script_body();
        assert!(!worker_script.contains("exists and is not a directory.\" >&2\n    exit"));
        assert!(
            !worker_script
                .contains("Repository already exists at ${repo_dir}; skipping clone.\"\n    exit")
        );
        assert!(!worker_script.contains("is not empty.\" >&2\n    exit"));
        assert!(worker_script.contains("printf 'success\\n' > \"${status_path}\""));
        assert!(worker_script.contains("printf 'failed\\n' > \"${status_path}\""));
    }

    #[test]
    fn build_up_config_populates_repo_env_from_slug() {
        let args = UpArgs {
            image_id: None,
            repo: Some("openai/codex.git".to_string()),
            branch: Some("main".to_string()),
            github_token: None,
            name: Some("my-agent".to_string()),
        };

        let config = build_up_config(&args).unwrap();
        assert_eq!(config.repo_slug.as_deref(), Some("openai/codex"));
        assert_eq!(
            config
                .sandbox_env
                .get("AGENTS_REPO_SLUG")
                .map(String::as_str),
            Some("openai/codex")
        );
        assert_eq!(
            config
                .sandbox_env
                .get("AGENTS_REPO_URL")
                .map(String::as_str),
            Some("https://github.com/openai/codex.git")
        );
        assert_eq!(
            config
                .sandbox_env
                .get("AGENTS_REPO_BRANCH")
                .map(String::as_str),
            Some("main")
        );
        assert_eq!(
            config
                .sandbox_env
                .get("AGENTS_REPO_DIR")
                .map(String::as_str),
            Some("codex")
        );
    }

    #[test]
    fn unique_workdir_volume_names_ignores_blank_and_deduplicates() {
        let sandboxes = vec![
            sandbox_info("sb-1", Some("agent-a")),
            sandbox_info("sb-2", Some("agent-a")),
            sandbox_info("sb-3", Some("agent-b")),
            sandbox_info("sb-4", Some("   ")),
            sandbox_info("sb-5", None),
        ];
        let names = unique_workdir_volume_names(&sandboxes);
        assert_eq!(names, vec!["agent-a".to_string(), "agent-b".to_string()]);
    }

    #[test]
    fn split_managed_workdir_volume_names_filters_unmanaged_names() {
        let (managed, unmanaged) = split_managed_workdir_volume_names(vec![
            "agent-3f95dd04-7b20-4041-b863-f6b4aa643490".to_string(),
            "dot-codex".to_string(),
            "agent-8cfebe14-f5c8-40e5-a718-51b4cd95f9cb".to_string(),
            "shared".to_string(),
        ]);
        assert_eq!(
            managed,
            vec![
                "agent-3f95dd04-7b20-4041-b863-f6b4aa643490".to_string(),
                "agent-8cfebe14-f5c8-40e5-a718-51b4cd95f9cb".to_string(),
            ]
        );
        assert_eq!(
            unmanaged,
            vec!["dot-codex".to_string(), "shared".to_string()]
        );
    }

    #[test]
    fn workdir_volume_name_for_sandbox_id_uses_sandbox_name() {
        let sandboxes = vec![
            sandbox_info("sb-1", Some("agent-a")),
            sandbox_info("sb-2", None),
        ];
        assert_eq!(
            workdir_volume_name_for_sandbox_id(&sandboxes, "sb-1").as_deref(),
            Some("agent-a")
        );
        assert!(workdir_volume_name_for_sandbox_id(&sandboxes, "sb-2").is_none());
    }

    #[test]
    fn workdir_volume_shared_with_other_sandboxes_detects_duplicates() {
        let sandboxes = vec![
            sandbox_info("sb-1", Some("agent-a")),
            sandbox_info("sb-2", Some("agent-a")),
            sandbox_info("sb-3", Some("agent-b")),
        ];
        assert!(workdir_volume_shared_with_other_sandboxes(
            &sandboxes, "sb-1", "agent-a"
        ));
        assert!(!workdir_volume_shared_with_other_sandboxes(
            &sandboxes, "sb-3", "agent-b"
        ));
    }

    #[test]
    fn build_codex_command_includes_prompt_and_model_flags() {
        let args = CodexRunArgs {
            sandbox_id: "sb-123".to_string(),
            prompt: "hello".to_string(),
            developer_instructions: None,
            model: CliCodexModel::Gpt53CodexSpark,
            reasoning_effort: CliCodexReasoningEffort::Xhigh,
            output_json: true,
            continue_last_session: false,
        };

        let command = build_codex_command(&args).build();
        assert!(command.contains(&"codex".to_string()));
        assert!(command.contains(&"--json".to_string()));
        assert_eq!(command.last().map(String::as_str), Some("hello"));
    }

    #[test]
    fn down_args_has_explicit_volume_cleanup_toggle() {
        let args = DownArgs {
            sandbox_id: Some("sb-1".to_string()),
            all: false,
            delete_workdir_volume: true,
        };
        assert!(args.delete_workdir_volume);
    }
}
