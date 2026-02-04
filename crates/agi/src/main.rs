use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use futures_util::stream::{self, StreamExt};
use ignore::WalkBuilder;
use modal_rs::agent_images::{
    AgentImageKind, DEFAULT_IMAGE_BUILDER_APP, ensure_image_builder_app, resolve_agent_image,
};
use modal_rs::volume::{Volume, VolumeFromNameOptions, VolumeUploadFile, VolumeUploadOptions};
use modal_rs::{
    App, AppOptions, Image, ModalClient, Sandbox, SandboxExecOptions, SandboxFilesystem,
    SandboxListOptions, SandboxSshOptions, Secret, SecretFromMapOptions, SystemErrorCode,
    VolumeFsVersion,
};
use path_slash::PathExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::{Duration, Instant, MissedTickBehavior};

const DEFAULT_WORKDIR: &str = "/workdir";
const DEFAULT_TIMEOUT_SECS: u32 = 86400;
const DEFAULT_IDLE_TIMEOUT_SECS: u32 = 86400;
const DEFAULT_ENCRYPTED_PORTS: &[u32] = &[3000, 4096, 5173, 8000, 8080, 8081];
const DEFAULT_UNENCRYPTED_PORTS: &[u32] = &[22];
const SANDBOX_FS_CHUNK_SIZE: usize = 16 * 1024 * 1024;
const UP_PARALLELISM: usize = 64;

#[derive(Parser)]
#[command(name = "agi")]
#[command(author, version, about = "Agent sandbox CLI", long_about = None)]
#[command(propagate_version = true)]
struct Cli {
    #[command(subcommand)]
    command: CommandGroup,
}

#[derive(Subcommand)]
enum CommandGroup {
    Codex(CodexArgs),
}

#[derive(Args)]
struct CodexArgs {
    #[command(subcommand)]
    command: CodexCommand,
}

#[derive(Subcommand)]
enum CodexCommand {
    Up(UpArgs),
    Exec(ExecArgs),
    Down(DownArgs),
    Pull(PullArgs),
    Cp(CpArgs),
    Tunnel(TunnelArgs),
}

#[derive(Args, Clone)]
struct CommonArgs {
    #[arg(long, help = "Modal environment")]
    env: Option<String>,
    #[arg(long, default_value = "agi", help = "Modal app name")]
    app: String,
}

#[derive(Args)]
struct UpArgs {
    #[command(flatten)]
    common: CommonArgs,
    #[arg(
        short = 'n',
        long = "count",
        default_value_t = 1,
        help = "Number of sandboxes"
    )]
    count: u32,
    #[arg(long, help = "Optional sandbox name (suffixes -<i> when count > 1)")]
    name: Option<String>,
    #[arg(long, default_value = "codex", help = "Agent image alias or image ID")]
    image: String,
    #[arg(
        long = "timeout",
        value_name = "SECONDS",
        default_value_t = DEFAULT_TIMEOUT_SECS,
        help = "Sandbox timeout in seconds"
    )]
    timeout: u32,
    #[arg(
        long = "idle-timeout",
        value_name = "SECONDS",
        default_value_t = DEFAULT_IDLE_TIMEOUT_SECS,
        help = "Sandbox idle timeout in seconds"
    )]
    idle_timeout: u32,
    #[arg(long, default_value = DEFAULT_WORKDIR, help = "Sandbox working directory")]
    workdir: String,
    #[arg(long, help = "Disable uploading current directory")]
    no_upload_cwd: bool,
    #[arg(long, help = "Disable dotenv secret injection")]
    no_dotenv: bool,
    #[arg(long, help = "Disable GITHUB_TOKEN injection")]
    no_github_token: bool,
    #[arg(long, help = "Disable copying ~/.codex/auth.json")]
    no_codex_auth: bool,
    #[arg(long, help = "Disable git setup in sandbox")]
    no_git_setup: bool,
    #[arg(long, default_value_t = default_put_concurrency(), help = "Parallel upload concurrency")]
    put_concurrency: usize,
    #[arg(value_name = "LOCAL:REMOTE", help = "Extra files to copy to sandbox")]
    extra: Vec<String>,
}

#[derive(Args)]
struct ExecArgs {
    #[command(flatten)]
    common: CommonArgs,
    #[command(flatten)]
    sandbox: SandboxSelector,
    #[arg(short = 'p', long, help = "Prompt to send to codex")]
    prompt: String,
    #[arg(long, default_value = "gpt-5.2", help = "Model to use")]
    model: String,
    #[arg(
        long,
        default_value = "low",
        help = "Reasoning effort (low|medium|high)"
    )]
    reasoning_effort: String,
    #[arg(
        long,
        default_value = "--last",
        help = "Resume session (--last or session id)"
    )]
    resume: String,
    #[arg(long, help = "Disable resume")]
    no_resume: bool,
}

#[derive(Args)]
struct DownArgs {
    #[command(flatten)]
    common: CommonArgs,
    #[command(flatten)]
    sandbox: SandboxSelector,
    #[arg(long, help = "Terminate all running sandboxes")]
    all: bool,
}

#[derive(Args)]
struct PullArgs {
    #[command(flatten)]
    common: CommonArgs,
    #[command(flatten)]
    sandbox: SandboxSelector,
    #[arg(long, help = "Pull from all running sandboxes")]
    all: bool,
    #[arg(long, default_value = "/", help = "Remote path to pull")]
    path: String,
    #[arg(long, default_value = ".", help = "Local destination")]
    local_path: String,
    #[arg(
        long = "no-recursive",
        alias = "no-recursion",
        help = "Disable recursive pull"
    )]
    no_recursive: bool,
}

#[derive(Args)]
struct CpArgs {
    #[command(flatten)]
    common: CommonArgs,
    #[command(flatten)]
    sandbox: SandboxSelector,
    #[arg(long, help = "Local path")]
    local_path: String,
    #[arg(long, help = "Remote path")]
    remote_path: String,
    #[arg(
        long = "no-recursive",
        alias = "no-recursion",
        help = "Disable recursive copy"
    )]
    no_recursive: bool,
    #[arg(long, default_value = DEFAULT_WORKDIR, help = "Workdir for relative remote paths")]
    workdir: String,
}

#[derive(Args)]
struct TunnelArgs {
    #[command(flatten)]
    common: CommonArgs,
    #[command(flatten)]
    sandbox: SandboxSelector,
    #[arg(long, help = "SSH public key paths (repeatable)")]
    pubkey_path: Vec<String>,
}

#[derive(Args, Clone)]
struct SandboxSelector {
    #[arg(long, conflicts_with = "sandbox_name", help = "Sandbox ID")]
    sandbox_id: Option<String>,
    #[arg(long, help = "Sandbox name")]
    sandbox_name: Option<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        CommandGroup::Codex(args) => match args.command {
            CodexCommand::Up(args) => up(args).await,
            CodexCommand::Exec(args) => exec_codex(args).await,
            CodexCommand::Down(args) => down(args).await,
            CodexCommand::Pull(args) => pull(args).await,
            CodexCommand::Cp(args) => cp(args).await,
            CodexCommand::Tunnel(args) => tunnel(args).await,
        },
    }
}

pub async fn env_name(client: &mut ModalClient, cli_env: &Option<String>) -> Result<String> {
    if let Some(env) = cli_env
        && !env.trim().is_empty()
    {
        return Ok(env.clone());
    }

    if let Some(env) = client.environment() {
        return Ok(env.to_string());
    }

    let environments = client.environments().list().await?;
    let mut environments: Vec<String> = environments
        .into_iter()
        .map(|item| item.name)
        .filter(|name| !name.trim().is_empty())
        .collect();

    environments.sort();
    environments.dedup();

    match environments.as_slice() {
        [] => bail!(
            "No environment specified and none found. Use --env or configure a default environment."
        ),
        [only] => Ok(only.clone()),
        _ => bail!(
            "Multiple environments found ({}). Use --env to select one.",
            environments.join(", ")
        ),
    }
}

fn default_put_concurrency() -> usize {
    std::cmp::max(num_cpus::get(), 32)
}

async fn up(args: UpArgs) -> Result<()> {
    if args.count == 0 {
        bail!("--count must be >= 1");
    }

    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, &args.common.env).await?;

    let app = client
        .app()
        .from_name(
            &args.common.app,
            &environment,
            AppOptions::create_if_missing(),
        )
        .await?;

    let image = resolve_image(&mut client, &environment, &args.image).await?;

    let workdir = normalize_abs_path(&args.workdir)?;

    let mut secrets: Vec<Secret> = Vec::new();

    if !args.no_github_token {
        let token = std::env::var("GITHUB_TOKEN")
            .context("GITHUB_TOKEN not set; use --no-github-token to skip")?;
        let secret = client
            .secrets()
            .from_map(
                HashMap::from_iter([("GITHUB_TOKEN".to_string(), token)]),
                &environment,
                SecretFromMapOptions::default(),
            )
            .await?;
        secrets.push(secret);
    }

    if !args.no_dotenv {
        match read_dotenv(&std::env::current_dir().context("resolve current directory")?) {
            Ok(env_map) => {
                if !env_map.is_empty() {
                    let secret = client
                        .secrets()
                        .from_map(env_map, &environment, SecretFromMapOptions::default())
                        .await?;
                    secrets.push(secret);
                }
            }
            Err(err) => {
                eprintln!("Warning: failed to read .env: {err}");
            }
        }
    }

    let codex_auth_bytes = if args.no_codex_auth {
        None
    } else {
        match read_codex_auth()? {
            Some(bytes) => Some(bytes),
            None => {
                eprintln!("Warning: ~/.codex/auth.json not found");
                None
            }
        }
    };

    let git_identity = if args.no_git_setup {
        None
    } else {
        read_git_identity()
    };

    let cwd = std::env::current_dir().context("resolve current directory")?;
    let upload_files = if args.no_upload_cwd {
        None
    } else {
        Some(Arc::new(collect_upload_files(&cwd)?))
    };

    let extra_specs = parse_extra_specs(&args.extra, &workdir)?;

    let ctx = Arc::new(UpContext {
        app,
        image,
        workdir,
        timeout: args.timeout,
        idle_timeout: args.idle_timeout,
        secrets,
        codex_auth_bytes,
        git_identity,
        upload_files,
        extra_specs,
        put_concurrency: args.put_concurrency,
        name: args.name,
        suffix_index: args.count > 1,
    });

    let base_client = client.clone();
    let count = args.count as usize;
    let concurrency = std::cmp::min(count, UP_PARALLELISM).max(1);

    let mut results = vec![None; count];
    let tasks: Vec<(usize, Result<String>)> = stream::iter(0..count)
        .map(|i| {
            let ctx = ctx.clone();
            let mut client = base_client.clone();
            async move {
                let id = create_and_setup_sandbox(&mut client, ctx, i).await;
                (i, id)
            }
        })
        .buffer_unordered(concurrency)
        .collect()
        .await;

    for (idx, result) in tasks {
        let id = result?;
        results[idx] = Some(id);
    }

    for id in results.into_iter().flatten() {
        println!("{id}");
    }

    Ok(())
}

struct UpContext {
    app: App,
    image: Image,
    workdir: String,
    timeout: u32,
    idle_timeout: u32,
    secrets: Vec<Secret>,
    codex_auth_bytes: Option<Vec<u8>>,
    git_identity: Option<GitIdentity>,
    upload_files: Option<Arc<Vec<(PathBuf, String)>>>,
    extra_specs: Vec<ExtraSpec>,
    put_concurrency: usize,
    name: Option<String>,
    suffix_index: bool,
}

#[derive(Clone)]
struct ExtraSpec {
    local_path: PathBuf,
    remote_path: String,
}

#[derive(Clone)]
struct GitIdentity {
    name: String,
    email: String,
}

async fn create_and_setup_sandbox(
    client: &mut ModalClient,
    ctx: Arc<UpContext>,
    index: usize,
) -> Result<String> {
    let mut options = modal_rs::SandboxOptions::default()
        .with_timeout(ctx.timeout)
        .with_idle_timeout(ctx.idle_timeout)
        .with_workdir(&ctx.workdir)
        .with_encrypted_ports(DEFAULT_ENCRYPTED_PORTS.to_vec())
        .with_unencrypted_ports(DEFAULT_UNENCRYPTED_PORTS.to_vec());

    if let Some(name) = sandbox_name(&ctx.name, index, ctx.suffix_index) {
        options = options.with_name(name);
    }

    if !ctx.secrets.is_empty() {
        options = options.with_secrets(ctx.secrets.clone());
    }

    let mut workdir_volume = None;
    if ctx.upload_files.is_some() {
        let volume_name = workdir_volume_name(&ctx.app, &ctx.name, index, ctx.suffix_index);
        let volume = client
            .volumes()
            .from_name(
                &volume_name,
                &ctx.app.environment,
                VolumeFromNameOptions::create_if_missing().with_version(VolumeFsVersion::V2),
            )
            .await?;
        options = options.with_volume(&volume, &ctx.workdir);
        workdir_volume = Some(volume);
    }

    let sandbox = Sandbox::create(client, &ctx.app, &ctx.image, options).await?;

    if let Some(bytes) = ctx.codex_auth_bytes.as_deref() {
        if let Err(err) = copy_codex_auth(client, &sandbox, bytes).await {
            eprintln!("Warning: failed to copy codex auth: {err}");
        }
    }

    if let (Some(files), Some(volume)) = (ctx.upload_files.as_ref(), workdir_volume.as_ref()) {
        upload_cwd(client, volume, files, ctx.put_concurrency).await?;
    }

    for spec in &ctx.extra_specs {
        upload_extra(client, &sandbox, spec, ctx.put_concurrency).await?;
    }

    if let Some(identity) = ctx.git_identity.as_ref() {
        setup_git(client, &sandbox, identity).await?;
    }

    Ok(sandbox.id().to_string())
}

fn sandbox_name(base: &Option<String>, index: usize, suffix_index: bool) -> Option<String> {
    let name = base.as_ref()?.trim();
    if name.is_empty() {
        return None;
    }
    if suffix_index {
        Some(format!("{name}-{index}"))
    } else {
        Some(name.to_string())
    }
}

fn workdir_volume_name(
    app: &App,
    base: &Option<String>,
    index: usize,
    suffix_index: bool,
) -> String {
    if let Some(name) = sandbox_name(base, index, suffix_index) {
        format!("{name}-workdir")
    } else {
        format!("{}-workdir-{}", app.id, index)
    }
}

async fn resolve_image(client: &mut ModalClient, environment: &str, image: &str) -> Result<Image> {
    if let Some(kind) = AgentImageKind::parse(image) {
        let builder_app =
            ensure_image_builder_app(client, environment, DEFAULT_IMAGE_BUILDER_APP).await?;
        let image = resolve_agent_image(client, environment, &builder_app, kind, true).await?;
        return Ok(image);
    }

    Ok(client.image().from_id(image).await?)
}

fn read_codex_auth() -> Result<Option<Vec<u8>>> {
    let path = expand_tilde("~/.codex/auth.json");
    if !path.exists() {
        return Ok(None);
    }
    let bytes = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
    Ok(Some(bytes))
}

async fn copy_codex_auth(client: &mut ModalClient, sandbox: &Sandbox, bytes: &[u8]) -> Result<()> {
    let mut fs = sandbox.filesystem(client).await?;
    fs.mkdir("/root/.codex", true).await?;
    write_remote_bytes(&mut fs, "/root/.codex/auth.json", bytes).await?;
    Ok(())
}

fn read_git_identity() -> Option<GitIdentity> {
    let name = read_git_config_value("user.name");
    let email = read_git_config_value("user.email");

    match (name, email) {
        (Some(name), Some(email)) if !name.trim().is_empty() && !email.trim().is_empty() => {
            Some(GitIdentity { name, email })
        }
        _ => {
            eprintln!("Warning: missing git user.name or user.email in local config");
            None
        }
    }
}

fn read_git_config_value(key: &str) -> Option<String> {
    let output = Command::new("git")
        .args(["config", "--global", key])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if value.is_empty() { None } else { Some(value) }
}

async fn setup_git(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    identity: &GitIdentity,
) -> Result<()> {
    if let Err(err) = run_exec(
        client,
        sandbox,
        vec![
            "gh".to_string(),
            "auth".to_string(),
            "setup-git".to_string(),
        ],
    )
    .await
    {
        eprintln!("Warning: gh auth setup-git failed: {err}");
    }

    if let Err(err) = run_exec(
        client,
        sandbox,
        vec![
            "git".to_string(),
            "config".to_string(),
            "--global".to_string(),
            "user.name".to_string(),
            identity.name.clone(),
        ],
    )
    .await
    {
        eprintln!("Warning: failed to set git user.name: {err}");
    }

    if let Err(err) = run_exec(
        client,
        sandbox,
        vec![
            "git".to_string(),
            "config".to_string(),
            "--global".to_string(),
            "user.email".to_string(),
            identity.email.clone(),
        ],
    )
    .await
    {
        eprintln!("Warning: failed to set git user.email: {err}");
    }

    Ok(())
}

async fn run_exec(client: &mut ModalClient, sandbox: &Sandbox, command: Vec<String>) -> Result<()> {
    let options = SandboxExecOptions::new(command);
    let result = sandbox.exec(client, options).await?;

    if let Some(stdout) = &result.stdout {
        io::stdout().write_all(stdout)?;
    }
    if let Some(stderr) = &result.stderr {
        io::stderr().write_all(stderr)?;
    }

    match result.exit_status {
        modal_rs::SandboxExecExitStatus::Code(0) => Ok(()),
        modal_rs::SandboxExecExitStatus::Code(code) => {
            bail!("Command failed with exit code {code}")
        }
        modal_rs::SandboxExecExitStatus::Signal(signal) => {
            bail!("Command terminated by signal {signal}")
        }
    }
}

async fn upload_cwd(
    client: &mut ModalClient,
    volume: &Volume,
    files: &Arc<Vec<(PathBuf, String)>>,
    concurrency: usize,
) -> Result<()> {
    let uploads = collect_volume_uploads(files, concurrency).await?;
    let options = VolumeUploadOptions::overwrite().with_put_concurrency(concurrency.max(1));
    client.volumes().upload(volume, uploads, options).await?;
    Ok(())
}

async fn collect_volume_uploads(
    files: &Arc<Vec<(PathBuf, String)>>,
    concurrency: usize,
) -> Result<Vec<VolumeUploadFile>> {
    let concurrency = concurrency.max(1);
    let results: Vec<Result<VolumeUploadFile>> = stream::iter(files.iter().cloned())
        .map(|(local_path, rel)| async move {
            let data = tokio::fs::read(&local_path)
                .await
                .with_context(|| format!("read file {}", local_path.display()))?;
            let mut upload = VolumeUploadFile::new(rel, data);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = tokio::fs::metadata(&local_path)
                    .await
                    .with_context(|| format!("read metadata {}", local_path.display()))?
                    .permissions()
                    .mode();
                upload = upload.with_mode(mode);
            }
            Ok(upload)
        })
        .buffer_unordered(concurrency)
        .collect()
        .await;

    let mut uploads = Vec::with_capacity(results.len());
    for result in results {
        uploads.push(result?);
    }
    Ok(uploads)
}

async fn upload_extra(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    spec: &ExtraSpec,
    concurrency: usize,
) -> Result<()> {
    let mut fs = sandbox.filesystem(client).await?;
    if spec.local_path.is_dir() {
        upload_directory(&mut fs, &spec.local_path, &spec.remote_path, concurrency).await?;
    } else {
        let remote = resolve_put_remote_path(&spec.local_path, Some(&spec.remote_path))?;
        upload_file(&mut fs, &spec.local_path, &remote).await?;
    }
    Ok(())
}

fn parse_extra_specs(extra: &[String], workdir: &str) -> Result<Vec<ExtraSpec>> {
    let mut specs = Vec::new();
    for raw in extra {
        let (local, remote) = raw.split_once(':').ok_or_else(|| {
            anyhow::anyhow!("invalid extra path '{}'; expected LOCAL:REMOTE", raw)
        })?;
        if local.trim().is_empty() || remote.trim().is_empty() {
            bail!("invalid extra path '{}'; expected LOCAL:REMOTE", raw);
        }
        let local_path = PathBuf::from(local);
        if !local_path.exists() {
            bail!("extra local path '{}' does not exist", local);
        }
        let remote_path = if remote.starts_with('/') {
            remote.to_string()
        } else {
            join_remote(workdir, remote)
        };
        specs.push(ExtraSpec {
            local_path,
            remote_path,
        });
    }
    Ok(specs)
}

fn expand_tilde(path: &str) -> PathBuf {
    if let Some(stripped) = path.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(stripped);
        }
    }
    if path == "~" {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home);
        }
    }
    PathBuf::from(path)
}

fn read_dotenv(root: &Path) -> Result<HashMap<String, String>> {
    let path = root.join(".env");
    if !path.exists() {
        return Ok(HashMap::new());
    }
    let contents = std::fs::read_to_string(&path)
        .with_context(|| format!("read .env at {}", path.display()))?;
    parse_dotenv(&contents)
}

fn parse_dotenv(contents: &str) -> Result<HashMap<String, String>> {
    let mut env = HashMap::new();
    for (idx, raw_line) in contents.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = if let Some(stripped) = line.strip_prefix("export ") {
            stripped.trim()
        } else {
            line
        };
        let Some((key, value)) = line.split_once('=') else {
            bail!("Invalid .env entry on line {}", idx + 1);
        };
        let key = key.trim();
        if key.is_empty() {
            bail!("Invalid .env entry on line {}", idx + 1);
        }
        let value = parse_dotenv_value(value.trim(), idx + 1)?;
        env.insert(key.to_string(), value);
    }
    Ok(env)
}

fn parse_dotenv_value(value: &str, line_no: usize) -> Result<String> {
    if value.is_empty() {
        return Ok(String::new());
    }
    let bytes = value.as_bytes();
    if bytes[0] == b'\'' && bytes.last() == Some(&b'\'') && value.len() >= 2 {
        return Ok(value[1..value.len() - 1].to_string());
    }
    if bytes[0] == b'"' && bytes.last() == Some(&b'"') && value.len() >= 2 {
        return unescape_dotenv_double_quoted(&value[1..value.len() - 1], line_no);
    }
    Ok(strip_inline_comment(value).trim().to_string())
}

fn unescape_dotenv_double_quoted(value: &str, line_no: usize) -> Result<String> {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some(other) => {
                return Err(anyhow::anyhow!(
                    "Invalid escape \\{} in .env line {}",
                    other,
                    line_no
                ));
            }
            None => {
                return Err(anyhow::anyhow!(
                    "Invalid trailing escape in .env line {}",
                    line_no
                ));
            }
        }
    }
    Ok(out)
}

fn strip_inline_comment(value: &str) -> &str {
    let mut chars = value.char_indices();
    while let Some((idx, ch)) = chars.next() {
        if ch == '#' {
            if idx == 0 {
                return "";
            }
            let prev = value[..idx].chars().last();
            if prev.map(|c| c.is_whitespace()).unwrap_or(false) {
                return value[..idx].trim_end();
            }
        }
    }
    value
}

fn collect_upload_files(root: &Path) -> Result<Vec<(PathBuf, String)>> {
    let root = root.to_path_buf();
    let root_for_filter = root.clone();
    let exclude_names: HashSet<OsString> = [OsString::from("target")].into_iter().collect();

    let walker = WalkBuilder::new(&root)
        .hidden(false)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .ignore(false)
        .parents(true)
        .filter_entry(move |entry| {
            if entry.path() == root_for_filter {
                return true;
            }
            if entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
                if entry.file_name() == ".git" {
                    return true;
                }
                if exclude_names.contains(entry.file_name()) {
                    return false;
                }
            }
            true
        })
        .build();

    let mut files = Vec::new();
    let mut seen = HashSet::new();

    for result in walker {
        let entry = result.context("walk directory")?;
        if entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
            continue;
        }
        let path = entry.into_path();
        add_upload_file(&root, &path, &mut files, &mut seen)?;
    }

    add_git_entries(&root, &mut files, &mut seen)?;

    if files.is_empty() {
        bail!("No files found to upload in {}", root.display());
    }

    Ok(files)
}

fn add_git_entries(
    root: &Path,
    files: &mut Vec<(PathBuf, String)>,
    seen: &mut HashSet<String>,
) -> Result<()> {
    let git_path = root.join(".git");
    if !git_path.exists() {
        return Ok(());
    }
    if git_path.is_file() {
        add_upload_file(root, &git_path, files, seen)?;
        return Ok(());
    }

    let mut stack = vec![git_path];
    while let Some(dir) = stack.pop() {
        for entry in
            std::fs::read_dir(&dir).with_context(|| format!("read directory {}", dir.display()))?
        {
            let entry = entry.with_context(|| format!("read entry in {}", dir.display()))?;
            let path = entry.path();
            let file_type = entry
                .file_type()
                .with_context(|| format!("read file type for {}", path.display()))?;
            if file_type.is_dir() {
                stack.push(path);
            } else if file_type.is_file() {
                add_upload_file(root, &path, files, seen)?;
            }
        }
    }
    Ok(())
}

fn add_upload_file(
    root: &Path,
    path: &Path,
    files: &mut Vec<(PathBuf, String)>,
    seen: &mut HashSet<String>,
) -> Result<()> {
    let rel = path
        .strip_prefix(root)
        .with_context(|| format!("path {} is not under {}", path.display(), root.display()))?;
    let rel = rel.to_slash_lossy().into_owned();
    if seen.insert(rel.clone()) {
        files.push((path.to_path_buf(), rel));
    }
    Ok(())
}

fn collect_all_files(root: &Path) -> Result<Vec<(PathBuf, String)>> {
    let root = root.to_path_buf();
    let walker = WalkBuilder::new(&root)
        .hidden(false)
        .git_ignore(false)
        .git_global(false)
        .git_exclude(false)
        .ignore(false)
        .parents(false)
        .build();

    let mut files = Vec::new();
    let mut seen = HashSet::new();

    for result in walker {
        let entry = result.context("walk directory")?;
        if entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
            continue;
        }
        let path = entry.into_path();
        add_upload_file(&root, &path, &mut files, &mut seen)?;
    }

    add_git_entries(&root, &mut files, &mut seen)?;

    if files.is_empty() {
        bail!("No files found to upload in {}", root.display());
    }

    Ok(files)
}

async fn upload_files(
    fs: &mut SandboxFilesystem,
    remote_root: &str,
    files: &Arc<Vec<(PathBuf, String)>>,
    concurrency: usize,
) -> Result<()> {
    let remote_root = normalize_remote_dir(remote_root);
    ensure_remote_dir(fs, &remote_root).await?;

    let mut dirs = HashSet::new();
    dirs.insert(remote_root.clone());

    for (_, rel) in files.iter() {
        let remote_path = join_remote(&remote_root, rel);
        if let Some(parent) = remote_parent(&remote_path) {
            dirs.insert(parent);
        }
    }

    for dir in dirs {
        ensure_remote_dir(fs, &dir).await?;
    }

    let fs_template = fs.clone();
    let concurrency = concurrency.max(1);
    let results: Vec<Result<()>> = stream::iter(files.iter().cloned())
        .map(|(local_path, rel)| {
            let remote_path = join_remote(&remote_root, &rel);
            let mut fs = fs_template.clone();
            async move { upload_file(&mut fs, &local_path, &remote_path).await }
        })
        .buffer_unordered(concurrency)
        .collect()
        .await;

    for result in results {
        result?;
    }

    Ok(())
}

async fn upload_directory(
    fs: &mut SandboxFilesystem,
    local_root: &Path,
    remote_root: &str,
    concurrency: usize,
) -> Result<()> {
    let files = collect_all_files(local_root)?;
    upload_files(fs, remote_root, &Arc::new(files), concurrency).await
}

async fn upload_file(
    fs: &mut SandboxFilesystem,
    local_path: &Path,
    remote_path: &str,
) -> Result<()> {
    let mut remote_file = fs.open(remote_path, "w").await?;
    let mut local_file = tokio::fs::File::open(local_path)
        .await
        .with_context(|| format!("open file {}", local_path.display()))?;
    let mut buffer = vec![0u8; SANDBOX_FS_CHUNK_SIZE];

    loop {
        let read = local_file.read(&mut buffer).await?;
        if read == 0 {
            break;
        }
        remote_file.write(&buffer[..read]).await?;
    }

    remote_file.flush().await?;
    remote_file.close().await?;
    Ok(())
}

async fn write_remote_bytes(
    fs: &mut SandboxFilesystem,
    remote_path: &str,
    bytes: &[u8],
) -> Result<()> {
    let mut remote_file = fs.open(remote_path, "w").await?;
    remote_file.write(bytes).await?;
    remote_file.flush().await?;
    remote_file.close().await?;
    Ok(())
}

fn normalize_abs_path(path: &str) -> Result<String> {
    if path.trim().is_empty() {
        bail!("Path cannot be empty.");
    }
    if !path.starts_with('/') {
        bail!("Path must be absolute: '{path}'");
    }

    let mut parts = Vec::new();
    for part in path.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            if parts.is_empty() {
                bail!("Path must be absolute without leading '..': '{path}'");
            }
            parts.pop();
            continue;
        }
        parts.push(part);
    }

    if parts.is_empty() {
        return Ok("/".to_string());
    }

    Ok(format!("/{}", parts.join("/")))
}

fn resolve_put_remote_path(local: &Path, remote_path: Option<&str>) -> Result<String> {
    let local_name = local_basename(local);
    let mut remote = match remote_path {
        Some(path) if path.ends_with('/') => format!("{}{}", path, local_name),
        Some(path) => path.to_string(),
        None => format!("/{}", local_name),
    };

    if local.is_dir() && !remote.ends_with('/') {
        remote.push('/');
    }
    Ok(remote)
}

fn local_basename(path: &Path) -> String {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .or_else(|| {
            path.components()
                .next_back()
                .and_then(|c| c.as_os_str().to_str())
        })
        .unwrap_or("upload");
    if name.is_empty() || name == "/" {
        "upload".to_string()
    } else {
        name.to_string()
    }
}

fn normalize_remote_dir(path: &str) -> String {
    if path == "/" {
        "/".to_string()
    } else {
        path.trim_end_matches('/').to_string()
    }
}

fn join_remote(base: &str, rel: &str) -> String {
    if base.is_empty() {
        return rel.to_string();
    }
    if base == "/" {
        return format!("/{}", rel.trim_start_matches('/'));
    }
    format!(
        "{}/{}",
        base.trim_end_matches('/'),
        rel.trim_start_matches('/')
    )
}

fn remote_parent(path: &str) -> Option<String> {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() || trimmed == "/" {
        return None;
    }
    let (parent, _) = trimmed.rsplit_once('/')?;
    if parent.is_empty() {
        Some("/".to_string())
    } else {
        Some(parent.to_string())
    }
}

async fn ensure_remote_dir(fs: &mut SandboxFilesystem, path: &str) -> Result<()> {
    if path.trim().is_empty() {
        return Ok(());
    }
    match fs.mkdir(path, true).await {
        Ok(()) => Ok(()),
        Err(modal_rs::Error::SandboxFilesystem {
            code: SystemErrorCode::Exist,
            ..
        }) => Ok(()),
        Err(err) => Err(err.into()),
    }
}

fn resolve_remote_path(path: &str, workdir: &str) -> Result<String> {
    if path.starts_with('/') {
        Ok(path.to_string())
    } else {
        Ok(join_remote(workdir, path))
    }
}

async fn exec_codex(args: ExecArgs) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, &args.common.env).await?;
    let sandbox =
        resolve_sandbox(&mut client, &args.sandbox, &args.common.app, &environment).await?;

    let mut command = vec![
        "codex".to_string(),
        "exec".to_string(),
        "--skip-git-repo-check".to_string(),
        "--yolo".to_string(),
        "--model".to_string(),
        args.model,
        "-c".to_string(),
        format!("model_reasoning_effort={}", args.reasoning_effort),
        "--json".to_string(),
        args.prompt,
    ];

    if !args.no_resume {
        command.push("--resume".to_string());
        command.push(args.resume);
    }

    stream_exec(&mut client, &sandbox, command).await
}

async fn stream_exec(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    command: Vec<String>,
) -> Result<()> {
    let options = SandboxExecOptions::new(command);
    let mut exec = sandbox.exec_stream(client, options).await?;

    let mut stdout_rx = exec
        .take_stdout()
        .context("exec stream did not provide stdout")?;
    let mut stderr_rx = exec
        .take_stderr()
        .context("exec stream did not provide stderr")?;
    let wait_handle = exec
        .take_wait()
        .context("exec stream did not provide wait handle")?;
    let poller = exec.poller();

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

    let poller = Arc::new(tokio::sync::Mutex::new(poller));
    let poller_handle = poller.clone();
    let exit_status = await_exit_with_poll(wait_handle, Duration::from_millis(200), move || {
        let poller_handle = poller_handle.clone();
        async move {
            let mut poller = poller_handle.lock().await;
            poller.poll_exit().await
        }
    })
    .await?;

    let shutdown_timeout = Duration::from_millis(200);
    join_with_timeout("stdout", &mut stdout_task, shutdown_timeout).await?;
    join_with_timeout("stderr", &mut stderr_task, shutdown_timeout).await?;

    match exit_status {
        modal_rs::SandboxExecExitStatus::Code(code) => {
            if code != 0 {
                std::process::exit(code);
            }
        }
        modal_rs::SandboxExecExitStatus::Signal(signal) => {
            bail!("Exec terminated by signal {signal}");
        }
    }

    Ok(())
}

async fn down(args: DownArgs) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, &args.common.env).await?;

    if args.all {
        let app = client
            .app()
            .from_name(&args.common.app, &environment, AppOptions::default())
            .await?;
        let sandboxes = client
            .sandboxes()
            .list(SandboxListOptions {
                app_id: Some(app.id),
                environment_name: Some(environment),
                include_finished: false,
                ..SandboxListOptions::default()
            })
            .await?;

        for info in sandboxes {
            let sandbox = Sandbox::from_id(&mut client, &info.id).await?;
            sandbox.terminate(&mut client).await?;
            println!("{}", info.id);
        }
        return Ok(());
    }

    let sandbox =
        resolve_sandbox(&mut client, &args.sandbox, &args.common.app, &environment).await?;
    let id = sandbox.id().to_string();
    sandbox.terminate(&mut client).await?;
    println!("{id}");
    Ok(())
}

async fn pull(args: PullArgs) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, &args.common.env).await?;
    let recursive = !args.no_recursive;
    let workdir = DEFAULT_WORKDIR;

    if args.all {
        let app = client
            .app()
            .from_name(&args.common.app, &environment, AppOptions::default())
            .await?;
        let sandboxes = client
            .sandboxes()
            .list(SandboxListOptions {
                app_id: Some(app.id),
                environment_name: Some(environment),
                include_finished: false,
                ..SandboxListOptions::default()
            })
            .await?;

        for info in sandboxes {
            let sandbox = Sandbox::from_id(&mut client, &info.id).await?;
            let local_root = PathBuf::from(&args.local_path)
                .join("sandboxes")
                .join(&info.id);
            if !local_root.exists() {
                std::fs::create_dir_all(&local_root).with_context(|| {
                    format!("Failed to create local directory {}", local_root.display())
                })?;
            }
            let remote = resolve_remote_path(&args.path, workdir)?;
            download_path(&mut client, &sandbox, &remote, &local_root, recursive).await?;
        }
        return Ok(());
    }

    let sandbox =
        resolve_sandbox(&mut client, &args.sandbox, &args.common.app, &environment).await?;
    let local_root = PathBuf::from(&args.local_path);
    let remote = resolve_remote_path(&args.path, workdir)?;
    download_path(&mut client, &sandbox, &remote, &local_root, recursive).await
}

async fn cp(args: CpArgs) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, &args.common.env).await?;
    let sandbox =
        resolve_sandbox(&mut client, &args.sandbox, &args.common.app, &environment).await?;
    let recursive = !args.no_recursive;

    let local = PathBuf::from(&args.local_path);
    if !local.exists() {
        bail!("Local path '{}' does not exist", local.display());
    }
    if local.is_dir() && !recursive {
        bail!("--no-recursive cannot be used when copying a directory");
    }

    let workdir = normalize_abs_path(&args.workdir)?;
    let remote_path = resolve_remote_path(&args.remote_path, &workdir)?;

    let mut fs = sandbox.filesystem(&mut client).await?;
    if local.is_dir() {
        upload_directory(&mut fs, &local, &remote_path, default_put_concurrency()).await?;
    } else {
        let remote = resolve_put_remote_path(&local, Some(&remote_path))?;
        upload_file(&mut fs, &local, &remote).await?;
    }

    Ok(())
}

async fn tunnel(args: TunnelArgs) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, &args.common.env).await?;
    let sandbox =
        resolve_sandbox(&mut client, &args.sandbox, &args.common.app, &environment).await?;

    let mut sources = args.pubkey_path.clone();
    if sources.is_empty() {
        let default_path = expand_tilde("~/.ssh/id_ed25519.pub");
        if default_path.exists() {
            sources.push(default_path.to_string_lossy().to_string());
        } else {
            bail!("No SSH public key found. Provide --pubkey-path.");
        }
    }

    for source in &sources {
        if source.contains("://") {
            bail!("SSH pubkey URLs are not supported: {source}");
        }
    }

    let mut options = SandboxSshOptions::default();
    options = options.with_public_key_sources(&sources).await?;

    let info = sandbox.start_ssh_tunnel(&mut client, options).await?;

    println!("Host: {}", info.host);
    println!("Port: {}", info.port);
    println!(
        "Command: ssh -o StrictHostKeyChecking=accept-new root@{} -p {}",
        info.host, info.port
    );
    Ok(())
}

async fn resolve_sandbox(
    client: &mut ModalClient,
    selector: &SandboxSelector,
    app_name: &str,
    environment: &str,
) -> Result<Sandbox> {
    if let Some(id) = &selector.sandbox_id {
        return Ok(Sandbox::from_id(client, id).await?);
    }
    if let Some(name) = &selector.sandbox_name {
        return Ok(Sandbox::from_name(client, app_name, name, Some(environment)).await?);
    }
    bail!("Provide --sandbox-id or --sandbox-name");
}

async fn download_path(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    remote_path: &str,
    local_root: &Path,
    recursive: bool,
) -> Result<()> {
    let mut fs = sandbox.filesystem(client).await?;

    match fs.open(remote_path, "r").await {
        Ok(mut file) => {
            if local_root.is_dir() {
                let dest = local_root.join(remote_basename(remote_path));
                download_file_to_path(&mut file, &dest).await?;
            } else {
                download_file_to_path(&mut file, local_root).await?;
            }
            file.close().await?;
        }
        Err(modal_rs::Error::SandboxFilesystem {
            code: SystemErrorCode::Isdir,
            ..
        }) => {
            if !recursive {
                bail!(
                    "Remote path '{}' is a directory. Use --recursive to download.",
                    remote_path
                );
            }
            download_directory(&mut fs, remote_path, local_root).await?;
        }
        Err(err) => return Err(err.into()),
    }

    Ok(())
}

async fn download_file_to_path(file: &mut modal_rs::SandboxFile, dest: &Path) -> Result<()> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("create directory {}", parent.display()))?;
    }
    let mut output =
        std::fs::File::create(dest).with_context(|| format!("create file {}", dest.display()))?;
    download_file_to_writer(file, &mut output).await?;
    output.flush()?;
    Ok(())
}

async fn download_directory(
    fs: &mut SandboxFilesystem,
    remote_root: &str,
    local_root: &Path,
) -> Result<()> {
    let remote_root = normalize_remote_dir(remote_root);

    if local_root.exists() && !local_root.is_dir() {
        bail!(
            "Local destination '{}' is not a directory.",
            local_root.display()
        );
    }

    if !local_root.exists() {
        std::fs::create_dir_all(local_root).with_context(|| {
            format!(
                "Failed to create local destination directory {}",
                local_root.display()
            )
        })?;
    }

    let mut pending = vec![remote_root.clone()];
    while let Some(dir) = pending.pop() {
        let entries = fs.ls(&dir).await?;
        for entry in entries {
            let child = modal_rs::sandbox_filesystem::join_ls_entry(&dir, &entry);
            match fs.open(&child, "r").await {
                Ok(mut file) => {
                    let relative = relative_remote_path(&remote_root, &child);
                    if relative.is_empty() {
                        file.close().await?;
                        continue;
                    }

                    let local_path = local_root.join(&relative);
                    download_file_to_path(&mut file, &local_path).await?;
                    file.close().await?;
                }
                Err(modal_rs::Error::SandboxFilesystem {
                    code: SystemErrorCode::Isdir,
                    ..
                }) => {
                    let relative = relative_remote_path(&remote_root, &child);
                    if !relative.is_empty() {
                        let local_dir = local_root.join(&relative);
                        if local_dir.exists() && !local_dir.is_dir() {
                            bail!(
                                "Local path '{}' exists and is not a directory.",
                                local_dir.display()
                            );
                        }
                        if !local_dir.exists() {
                            std::fs::create_dir_all(&local_dir).with_context(|| {
                                format!("Failed to create directory {}", local_dir.display())
                            })?;
                        }
                    }
                    pending.push(child);
                }
                Err(err) => return Err(err.into()),
            }
        }
    }

    Ok(())
}

async fn download_file_to_writer(
    file: &mut modal_rs::SandboxFile,
    writer: &mut dyn Write,
) -> Result<()> {
    loop {
        let chunk = file.read(Some(SANDBOX_FS_CHUNK_SIZE as u32)).await?;
        if chunk.is_empty() {
            break;
        }
        writer.write_all(&chunk)?;
    }
    writer.flush()?;
    Ok(())
}

fn remote_basename(remote_path: &str) -> String {
    let trimmed = remote_path.trim_end_matches('/');
    let name = trimmed.rsplit('/').next().unwrap_or("");
    if name.is_empty() {
        "download".to_string()
    } else {
        name.to_string()
    }
}

fn relative_remote_path(remote_root: &str, full_path: &str) -> String {
    if remote_root == "/" {
        return full_path.trim_start_matches('/').to_string();
    }

    let stripped = full_path.strip_prefix(remote_root).unwrap_or(full_path);
    stripped.trim_start_matches('/').to_string()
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

async fn await_exit_with_poll<F, Fut, E>(
    mut wait_handle: tokio::task::JoinHandle<Result<modal_rs::SandboxExecExitStatus, E>>,
    poll_interval: Duration,
    mut poll: F,
) -> Result<modal_rs::SandboxExecExitStatus>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<Option<modal_rs::SandboxExecExitStatus>, E>>,
    E: std::error::Error + Send + Sync + 'static,
{
    let start = Instant::now() + poll_interval;
    let mut ticker = tokio::time::interval_at(start, poll_interval);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            res = &mut wait_handle => {
                return match res {
                    Ok(result) => result.map_err(anyhow::Error::from),
                    Err(err) => bail!("exec wait task failed: {err}"),
                };
            }
            _ = ticker.tick() => {
                if let Some(status) = poll().await? {
                    wait_handle.abort();
                    return Ok(status);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_dotenv_basic() {
        let input = r#"
            # comment
            FOO=bar
            export BAZ="hello\nworld"
            QUOTED='single value'
            TRAIL=stuff # inline comment
        "#;
        let env = parse_dotenv(input).expect("parse dotenv");
        assert_eq!(env.get("FOO").unwrap(), "bar");
        assert_eq!(env.get("BAZ").unwrap(), "hello\nworld");
        assert_eq!(env.get("QUOTED").unwrap(), "single value");
        assert_eq!(env.get("TRAIL").unwrap(), "stuff");
    }

    #[test]
    fn sandbox_name_suffixing() {
        let base = Some("demo".to_string());
        assert_eq!(sandbox_name(&base, 0, true).as_deref(), Some("demo-0"));
        assert_eq!(sandbox_name(&base, 1, true).as_deref(), Some("demo-1"));
        assert_eq!(sandbox_name(&base, 0, false).as_deref(), Some("demo"));
    }

    #[test]
    fn parse_extra_specs_uses_workdir_for_relative() {
        let temp_dir = std::env::temp_dir();
        let local_path = temp_dir.join("agi-extra-test.txt");
        std::fs::write(&local_path, "ok").expect("write temp file");
        let spec = format!("{}:subdir/file.txt", local_path.to_string_lossy());
        let specs = parse_extra_specs(&[spec], "/workdir").expect("parse specs");
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].remote_path, "/workdir/subdir/file.txt");
    }

    #[test]
    fn workdir_volume_name_uses_sandbox_name_when_set() {
        let app = App::new("ap-123", "agi", "main");
        let base = Some("demo".to_string());
        assert_eq!(workdir_volume_name(&app, &base, 0, false), "demo-workdir");
        assert_eq!(workdir_volume_name(&app, &base, 2, true), "demo-2-workdir");
    }

    #[test]
    fn workdir_volume_name_falls_back_to_app_id() {
        let app = App::new("ap-123", "agi", "main");
        let base = None;
        assert_eq!(
            workdir_volume_name(&app, &base, 0, false),
            "ap-123-workdir-0"
        );
    }
}
