use std::collections::HashMap;
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;

use anyhow::{Result, anyhow};
use clap::{ArgAction, ArgGroup, Args, Parser, Subcommand};
use colored::Colorize;
use serde_json::Value;

use crate::context::{self, ColorMode};
use crate::ops;
use crate::ops::auth_config;
use crate::ops::image::{
    DEFAULT_IMAGE_BUILD_APP_NAME, ImageBuildRecipe, parse_env_assignments, parse_image_build_base,
    parse_image_copy_spec,
};
use crate::ops::shell::{
    ShellFlowRequest, ShellLaunchOptions, parse_shell_command, run_shell_flow,
};
use crate::tui;

const DEFAULT_TASK_WAIT_TIMEOUT_SECS: f32 = 50.0;

#[derive(Debug, Parser)]
#[command(name = "modalrs")]
#[command(about = "Operator-focused Modal CLI and TUI for modal-rs", long_about = None)]
#[command(version)]
pub struct Cli {
    #[command(flatten)]
    global: GlobalArgs,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Clone, Args)]
struct GlobalArgs {
    #[arg(long, global = true)]
    profile: Option<String>,
    #[arg(long, global = true)]
    environment: Option<String>,
    #[arg(long, global = true, value_enum, default_value_t = ColorMode::Auto)]
    color: ColorMode,
}

#[derive(Debug, Subcommand)]
enum Command {
    App(AppCommand),
    Dict(DictCommand),
    Container(ContainerCommand),
    Billing(BillingCommand),
    Image(ImageCommand),
    Agent(AgentCommand),
    Sandbox(SandboxCommand),
    Shell(ShellArgs),
    Queue(QueueCommand),
    Volume(VolumeCommand),
    Nfs(NfsCommand),
    Secret(SecretCommand),
    Environment(EnvironmentCommand),
    Profile(ProfileCommand),
    Config(ConfigCommand),
    Token(TokenCommand),
    #[command(hide = true)]
    Cluster(ClusterCommand),
    Tui,
}

#[derive(Debug, Args)]
struct AppCommand {
    #[command(subcommand)]
    command: AppSubcommand,
}

#[derive(Debug, Subcommand)]
enum AppSubcommand {
    List(JsonArgs),
    Logs(AppLogsArgs),
    History(AppHistoryArgs),
    Rollback(AppRollbackArgs),
    Dashboard(AppDashboardArgs),
    Stop(AppStopArgs),
}

#[derive(Debug, Args)]
struct JsonArgs {
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct AppLogsArgs {
    app: String,
    #[arg(long, action = ArgAction::Set, default_value_t = true)]
    follow: bool,
}

#[derive(Debug, Args)]
struct AppHistoryArgs {
    app: String,
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct AppStopArgs {
    app: String,
}

#[derive(Debug, Args)]
struct AppRollbackArgs {
    app: String,
    version: Option<String>,
}

#[derive(Debug, Args)]
struct AppDashboardArgs {
    app: String,
    #[arg(long = "no-open")]
    no_open: bool,
}

#[derive(Debug, Args)]
struct DictCommand {
    #[command(subcommand)]
    command: DictSubcommand,
}

#[derive(Debug, Subcommand)]
enum DictSubcommand {
    Create(NameArgs),
    List(JsonArgs),
    Clear(DictClearArgs),
    Delete(DictDeleteArgs),
    Get(DictGetArgs),
    Items(DictItemsArgs),
}

#[derive(Debug, Args)]
struct DictClearArgs {
    name: String,
    #[arg(short = 'y', long = "yes")]
    yes: bool,
}

#[derive(Debug, Args)]
struct DictDeleteArgs {
    name: String,
    #[arg(long)]
    allow_missing: bool,
    #[arg(short = 'y', long = "yes")]
    yes: bool,
}

#[derive(Debug, Args)]
struct DictGetArgs {
    name: String,
    key: String,
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct DictItemsArgs {
    name: String,
    n: Option<usize>,
    #[arg(short = 'a', long = "all")]
    all: bool,
    #[arg(short = 'r', long = "repr")]
    repr: bool,
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct ContainerCommand {
    #[command(subcommand)]
    command: ContainerSubcommand,
}

#[derive(Debug, Subcommand)]
enum ContainerSubcommand {
    List(JsonArgs),
    Logs(ContainerLogsArgs),
    Exec(ContainerExecArgs),
    Stop(ContainerStopArgs),
}

#[derive(Debug, Args)]
struct ContainerLogsArgs {
    id: String,
    #[arg(long, action = ArgAction::Set, default_value_t = true)]
    follow: bool,
    #[arg(long)]
    timestamps: bool,
}

#[derive(Debug, Args)]
struct ContainerExecArgs {
    id: String,
    #[arg(long, default_value_t = false)]
    pty: bool,
    #[arg(required = true, trailing_var_arg = true)]
    command: Vec<String>,
}

#[derive(Debug, Args)]
struct ContainerStopArgs {
    id: String,
}

#[derive(Debug, Args)]
struct BillingCommand {
    #[command(subcommand)]
    command: BillingSubcommand,
}

#[derive(Debug, Subcommand)]
enum BillingSubcommand {
    Report(BillingReportArgs),
}

#[derive(Debug, Args)]
struct BillingReportArgs {
    #[arg(long)]
    resolution: Option<String>,
    #[arg(long = "tag")]
    tags: Vec<String>,
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct ImageCommand {
    #[command(subcommand)]
    command: ImageSubcommand,
}

#[derive(Debug, Subcommand)]
enum ImageSubcommand {
    Build(ImageBuildArgs),
}

#[derive(Debug, Args)]
#[command(group(
    ArgGroup::new("base")
        .required(false)
        .args(["from", "debian_slim"])
))]
struct ImageBuildArgs {
    #[arg(long)]
    from: Option<String>,
    #[arg(long)]
    debian_slim: bool,
    #[arg(long, default_value = DEFAULT_IMAGE_BUILD_APP_NAME)]
    app: String,
    #[arg(
        long = "add-python",
        value_name = "VERSION",
        num_args = 0..=1,
        default_missing_value = "3.11"
    )]
    add_python: Option<String>,
    #[arg(long = "apt-install", value_name = "PACKAGE")]
    apt_install: Vec<String>,
    #[arg(long = "pip-install", value_name = "PACKAGE")]
    pip_install: Vec<String>,
    #[arg(long = "requirements", value_name = "PATH")]
    requirements: Option<PathBuf>,
    #[arg(long = "copy-file", value_name = "LOCAL_PATH:REMOTE_PATH")]
    copy_file: Vec<String>,
    #[arg(long = "copy-dir", value_name = "LOCAL_DIR:REMOTE_PATH")]
    copy_dir: Vec<String>,
    #[arg(long = "run", value_name = "COMMAND")]
    run: Vec<String>,
    #[arg(long = "env", value_name = "KEY=VALUE")]
    env: Vec<String>,
    #[arg(long)]
    workdir: Option<String>,
    #[arg(long)]
    force_build: bool,
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct AgentCommand {
    #[command(subcommand)]
    command: AgentSubcommand,
}

#[derive(Debug, Subcommand)]
enum AgentSubcommand {
    Codex(CodexCommand),
}

#[derive(Debug, Args)]
struct CodexCommand {
    #[command(subcommand)]
    command: CodexSubcommand,
}

#[derive(Debug, Subcommand)]
enum CodexSubcommand {
    Up(AgentCodexUpArgs),
    Down(AgentCodexDownArgs),
    Exec(AgentCodexExecArgs),
    Stream(AgentCodexStreamArgs),
    Spawn(AgentCodexSpawnArgs),
    Poll(AgentCodexPollArgs),
}

#[derive(Debug, Args)]
struct AgentCodexUpArgs {
    #[arg(long = "with-volume", value_name = "NAME")]
    with_volume: Option<String>,
    #[arg(long)]
    workdir: Option<String>,
    #[arg(long, value_name = "OWNER/REPO")]
    repo: Option<String>,
    #[arg(long, default_value = "main")]
    branch: String,
    #[arg(long)]
    timeout: Option<u32>,
    #[arg(long = "idle-timeout")]
    idle_timeout: Option<u32>,
    #[arg(long = "secret", value_name = "NAME")]
    secret_names: Vec<String>,
    #[arg(long = "env", value_name = "KEY=VALUE")]
    env: Vec<String>,
    #[arg(long, action = ArgAction::Set, default_value_t = true)]
    pty: bool,
    #[arg(long = "image-id")]
    image_id: Option<String>,
}

#[derive(Debug, Args)]
struct AgentCodexDownArgs {
    #[arg(long = "sandbox-id", value_name = "SB_ID")]
    sandbox_ids: Vec<String>,
    #[arg(long = "cleanup-volume")]
    cleanup_volume: bool,
}

#[derive(Debug, Args)]
struct AgentCodexExecArgs {
    #[arg(long = "sandbox-id")]
    sandbox_id: String,
    #[arg(long)]
    model: Option<String>,
    #[arg(long = "reasoning-effort")]
    reasoning_effort: Option<String>,
    #[arg(long = "developer-instructions")]
    developer_instructions: Option<String>,
    #[arg(long = "env", value_name = "KEY=VALUE")]
    env: Vec<String>,
    #[arg(long = "secret", value_name = "NAME")]
    secret_names: Vec<String>,
    #[arg(long)]
    timeout: Option<u32>,
    #[arg(long)]
    workdir: Option<String>,
    prompt: String,
}

#[derive(Debug, Args)]
struct AgentCodexStreamArgs {
    #[arg(long = "sandbox-id")]
    sandbox_id: String,
    #[arg(long)]
    model: Option<String>,
    #[arg(long = "reasoning-effort")]
    reasoning_effort: Option<String>,
    #[arg(long = "developer-instructions")]
    developer_instructions: Option<String>,
    #[arg(long = "env", value_name = "KEY=VALUE")]
    env: Vec<String>,
    #[arg(long = "secret", value_name = "NAME")]
    secret_names: Vec<String>,
    #[arg(long)]
    timeout: Option<u32>,
    #[arg(long)]
    workdir: Option<String>,
    prompt: String,
}

#[derive(Debug, Args)]
struct AgentCodexSpawnArgs {
    #[arg(long = "sandbox-id")]
    sandbox_id: String,
    #[arg(long)]
    model: Option<String>,
    #[arg(long = "reasoning-effort")]
    reasoning_effort: Option<String>,
    #[arg(long = "developer-instructions")]
    developer_instructions: Option<String>,
    #[arg(long = "env", value_name = "KEY=VALUE")]
    env: Vec<String>,
    #[arg(long = "secret", value_name = "NAME")]
    secret_names: Vec<String>,
    #[arg(long)]
    timeout: Option<u32>,
    #[arg(long)]
    workdir: Option<String>,
    prompt: String,
}

#[derive(Debug, Args)]
struct AgentCodexPollArgs {
    task_id: String,
}

#[derive(Debug, Args)]
struct SandboxCommand {
    #[command(subcommand)]
    command: SandboxSubcommand,
}

#[derive(Debug, Subcommand)]
enum SandboxSubcommand {
    List(SandboxListArgs),
    Create(SandboxCreateArgs),
    Terminate(SandboxTerminateArgs),
    Tunnels(SandboxTunnelsArgs),
    Shell(SandboxShellArgs),
    Ssh(SshArgs),
    Fs(SandboxFsCommand),
}

#[derive(Debug, Args)]
struct SandboxListArgs {
    #[arg(long)]
    include_finished: bool,
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct SandboxCreateArgs {
    #[arg(long)]
    app: String,
    #[arg(long)]
    image_id: String,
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
    #[arg(long = "secret", value_name = "NAME")]
    secret_names: Vec<String>,
    #[arg(long = "pubkey", value_name = "PATH_OR_URL")]
    pubkey_sources: Vec<String>,
    #[arg(long = "env-key", value_name = "KEY")]
    env_keys: Vec<String>,
    #[arg(long = "identity-file", value_name = "PATH")]
    identity_file: Option<String>,
}

#[derive(Debug, Args)]
#[command(group(ArgGroup::new("target").required(true).args(["id", "all"])))]
struct SandboxTerminateArgs {
    id: Option<String>,
    #[arg(long)]
    all: bool,
}

#[derive(Debug, Args)]
struct SandboxTunnelsArgs {
    id: String,
    #[arg(long, default_value_t = DEFAULT_TASK_WAIT_TIMEOUT_SECS)]
    timeout_secs: f32,
    #[arg(long = "pubkey", value_name = "PATH_OR_URL")]
    pubkey_sources: Vec<String>,
    #[arg(long = "env-key", value_name = "KEY")]
    env_keys: Vec<String>,
    #[arg(long = "identity-file", value_name = "PATH")]
    identity_file: Option<String>,
    #[arg(long = "no-add-ssh-config")]
    no_add_ssh_config: bool,
}

#[derive(Debug, Args)]
struct SandboxShellArgs {
    id: String,
    #[arg(short = 'c', long = "cmd")]
    cmd: Option<String>,
    #[arg(long, action = ArgAction::Set, default_value_t = true)]
    pty: bool,
    #[arg(long, default_value_t = DEFAULT_TASK_WAIT_TIMEOUT_SECS)]
    task_wait_timeout_secs: f32,
}

#[derive(Debug, Args)]
struct ShellArgs {
    reference: Option<String>,
    #[arg(short = 'c', long = "cmd")]
    cmd: Option<String>,
    #[arg(long, action = ArgAction::Set, default_value_t = true)]
    pty: bool,
    #[arg(long, default_value_t = DEFAULT_TASK_WAIT_TIMEOUT_SECS)]
    task_wait_timeout_secs: f32,
    #[arg(long)]
    app: Option<String>,
    #[arg(long)]
    name: Option<String>,
    #[arg(long = "image-id")]
    image_id: Option<String>,
    #[arg(long = "from")]
    from: Option<String>,
    #[arg(long = "debian-slim")]
    debian_slim: bool,
    #[arg(long = "apt-install", value_name = "PACKAGE[,PACKAGE...]")]
    apt_packages: Vec<String>,
    #[arg(long = "run-command", value_name = "CMD")]
    run_commands: Vec<String>,
    #[arg(long = "secret", value_name = "NAME")]
    secret_names: Vec<String>,
    #[arg(long = "volume", value_name = "NAME[:MOUNT_PATH]")]
    volume_mounts: Vec<String>,
    #[arg(long = "env", value_name = "KEY=VALUE")]
    env: Vec<String>,
    #[arg(long)]
    workdir: Option<String>,
    #[arg(long = "cpu-milli", value_name = "MILLI")]
    cpu_milli: Option<u32>,
    #[arg(long = "memory-mb", value_name = "MIB")]
    memory_mb: Option<u32>,
    #[arg(long = "gpu", value_name = "GPU_TYPE")]
    gpu_type: Option<String>,
    #[arg(long = "cloud", value_name = "PROVIDER")]
    cloud_provider: Option<String>,
    #[arg(long = "region", value_name = "REGION")]
    regions: Vec<String>,
    #[arg(long = "add-local", value_name = "SRC[:TARGET]")]
    local_files: Vec<String>,
    #[arg(long = "local-mount-path", value_name = "PATH")]
    local_mount_path: Option<String>,
}

#[derive(Debug, Args)]
struct SshArgs {
    id: String,
    #[arg(long = "pubkey", value_name = "PATH_OR_URL")]
    pubkey_sources: Vec<String>,
    #[arg(long = "env-key", value_name = "KEY")]
    env_keys: Vec<String>,
    #[arg(long = "identity-file", value_name = "PATH")]
    identity_file: Option<String>,
    #[arg(long = "add-ssh-config")]
    add_ssh_config: bool,
}

#[derive(Debug, Args)]
struct SandboxFsCommand {
    #[command(subcommand)]
    command: SandboxFsSubcommand,
}

#[derive(Debug, Subcommand)]
enum SandboxFsSubcommand {
    Ls(SandboxFsLsArgs),
    Get(SandboxFsGetArgs),
    Put(SandboxFsPutArgs),
    Rm(SandboxFsRmArgs),
    Mkdir(SandboxFsMkdirArgs),
}

#[derive(Debug, Args)]
struct SandboxFsLsArgs {
    sandbox_id: String,
    path: String,
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct SandboxFsGetArgs {
    sandbox_id: String,
    remote_path: String,
    local_destination: PathBuf,
    #[arg(long)]
    zip: bool,
    #[arg(long)]
    force: bool,
}

#[derive(Debug, Args)]
struct SandboxFsPutArgs {
    sandbox_id: String,
    local_path: PathBuf,
    remote_path: String,
    #[arg(long)]
    force: bool,
}

#[derive(Debug, Args)]
struct SandboxFsRmArgs {
    sandbox_id: String,
    remote_path: String,
    #[arg(long)]
    recursive: bool,
}

#[derive(Debug, Args)]
struct SandboxFsMkdirArgs {
    sandbox_id: String,
    remote_path: String,
    #[arg(long)]
    parents: bool,
}

#[derive(Debug, Args)]
struct QueueCommand {
    #[command(subcommand)]
    command: QueueSubcommand,
}

#[derive(Debug, Subcommand)]
enum QueueSubcommand {
    List(JsonArgs),
    Create(NameArgs),
    Delete(NameArgs),
    Clear(QueueClearArgs),
    Peek(QueuePeekArgs),
    Len(QueueLenArgs),
    Get(QueueGetArgs),
    Put(QueuePutArgs),
}

#[derive(Debug, Args)]
struct NameArgs {
    name: String,
}

#[derive(Debug, Args)]
struct QueueClearArgs {
    name: String,
    #[arg(long)]
    partition: Option<String>,
    #[arg(long)]
    all: bool,
}

#[derive(Debug, Args)]
struct QueuePeekArgs {
    name: String,
    n: Option<usize>,
    #[arg(long)]
    partition: Option<String>,
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct QueueLenArgs {
    name: String,
    #[arg(long)]
    partition: Option<String>,
    #[arg(long)]
    total: bool,
}

#[derive(Debug, Args)]
struct QueueGetArgs {
    name: String,
    #[arg(long)]
    partition: Option<String>,
    #[arg(long)]
    blocking: bool,
    #[arg(long)]
    timeout_secs: Option<f64>,
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct QueuePutArgs {
    name: String,
    value: String,
    #[arg(long)]
    partition: Option<String>,
}

#[derive(Debug, Args)]
struct VolumeCommand {
    #[command(subcommand)]
    command: VolumeSubcommand,
}

#[derive(Debug, Subcommand)]
enum VolumeSubcommand {
    Create(VolumeCreateArgs),
    Delete(NameArgs),
    Rename(VolumeRenameArgs),
    List(JsonArgs),
    Ls(VolumeLsArgs),
    Get(VolumeGetArgs),
    Put(VolumePutArgs),
    Rm(VolumeRmArgs),
    Cp(VolumeCpArgs),
}

#[derive(Debug, Args)]
struct VolumeCreateArgs {
    name: String,
    #[arg(long)]
    allow_existing: bool,
}

#[derive(Debug, Args)]
struct VolumeRenameArgs {
    name: String,
    new_name: String,
}

#[derive(Debug, Args)]
struct VolumeLsArgs {
    name: String,
    path: Option<String>,
    #[arg(long)]
    recursive: bool,
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct VolumeGetArgs {
    name: String,
    remote_path: String,
    local_destination: PathBuf,
    #[arg(long)]
    zip: bool,
    #[arg(long)]
    force: bool,
}

#[derive(Debug, Args)]
struct VolumePutArgs {
    name: String,
    local_path: PathBuf,
    remote_path: String,
    #[arg(long)]
    force: bool,
}

#[derive(Debug, Args)]
struct VolumeRmArgs {
    name: String,
    remote_path: String,
    #[arg(long)]
    recursive: bool,
}

#[derive(Debug, Args)]
struct VolumeCpArgs {
    name: String,
    #[arg(required = true, num_args = 2..)]
    paths: Vec<String>,
    #[arg(long)]
    recursive: bool,
}

#[derive(Debug, Args)]
struct NfsCommand {
    #[command(subcommand)]
    command: NfsSubcommand,
}

#[derive(Debug, Subcommand)]
enum NfsSubcommand {
    Create(NfsCreateArgs),
    Delete(NameArgs),
    List(JsonArgs),
    Ls(NfsLsArgs),
    Get(NfsGetArgs),
    Put(NfsPutArgs),
    Rm(NfsRmArgs),
}

#[derive(Debug, Args)]
struct NfsCreateArgs {
    name: String,
    #[arg(long)]
    allow_existing: bool,
}

#[derive(Debug, Args)]
struct NfsLsArgs {
    name: String,
    path: Option<String>,
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct NfsGetArgs {
    name: String,
    remote_path: String,
    local_destination: PathBuf,
    #[arg(long)]
    zip: bool,
    #[arg(long)]
    force: bool,
}

#[derive(Debug, Args)]
struct NfsPutArgs {
    name: String,
    local_path: PathBuf,
    remote_path: String,
}

#[derive(Debug, Args)]
struct NfsRmArgs {
    name: String,
    remote_path: String,
    #[arg(long)]
    recursive: bool,
}

#[derive(Debug, Args)]
struct SecretCommand {
    #[command(subcommand)]
    command: SecretSubcommand,
}

#[derive(Debug, Subcommand)]
enum SecretSubcommand {
    List(JsonArgs),
    Create(SecretCreateArgs),
    Delete(NameArgs),
}

#[derive(Debug, Args)]
struct SecretCreateArgs {
    name: String,
    #[arg(required = true)]
    keyvalues: Vec<String>,
}

#[derive(Debug, Args)]
struct EnvironmentCommand {
    #[command(subcommand)]
    command: EnvironmentSubcommand,
}

#[derive(Debug, Subcommand)]
enum EnvironmentSubcommand {
    List(JsonArgs),
    Create(NameArgs),
    Update(EnvironmentUpdateArgs),
    Delete(NameArgs),
}

#[derive(Debug, Args)]
#[command(group(ArgGroup::new("changes").required(true).args(["name", "webhook_suffix"])))]
struct EnvironmentUpdateArgs {
    current_name: String,
    #[arg(long)]
    name: Option<String>,
    #[arg(long)]
    webhook_suffix: Option<String>,
}

#[derive(Debug, Args)]
struct ProfileCommand {
    #[command(subcommand)]
    command: ProfileSubcommand,
}

#[derive(Debug, Subcommand)]
enum ProfileSubcommand {
    Current,
    List(JsonArgs),
    Activate(ProfileActivateArgs),
}

#[derive(Debug, Args)]
struct ProfileActivateArgs {
    profile: String,
}

#[derive(Debug, Args)]
struct ConfigCommand {
    #[command(subcommand)]
    command: ConfigSubcommand,
}

#[derive(Debug, Subcommand)]
enum ConfigSubcommand {
    Show(ConfigShowArgs),
    SetEnvironment(NameArgs),
}

#[derive(Debug, Args)]
struct ConfigShowArgs {
    #[arg(long, default_value_t = true)]
    redact: bool,
}

#[derive(Debug, Args)]
struct TokenCommand {
    #[command(subcommand)]
    command: TokenSubcommand,
}

#[derive(Debug, Subcommand)]
enum TokenSubcommand {
    Info,
    Set(TokenSetArgs),
    New(TokenNewArgs),
}

#[derive(Debug, Args)]
struct TokenSetArgs {
    #[arg(long)]
    token_id: Option<String>,
    #[arg(long)]
    token_secret: Option<String>,
    #[arg(long)]
    profile: Option<String>,
    #[arg(long, default_value_t = true)]
    activate: bool,
    #[arg(long, default_value_t = true)]
    verify: bool,
}

#[derive(Debug, Args)]
struct TokenNewArgs {
    #[arg(long)]
    profile: Option<String>,
    #[arg(long, default_value_t = true)]
    activate: bool,
    #[arg(long, default_value_t = true)]
    verify: bool,
    #[arg(long)]
    source: Option<String>,
}

#[derive(Debug, Args)]
struct ClusterCommand {
    #[command(subcommand)]
    command: ClusterSubcommand,
}

#[derive(Debug, Subcommand)]
enum ClusterSubcommand {
    List(JsonArgs),
    Exec(ClusterExecArgs),
}

#[derive(Debug, Args)]
struct ClusterExecArgs {
    cluster_id: String,
    #[arg(long, default_value_t = 0)]
    rank: usize,
    #[arg(long, default_value_t = false)]
    pty: bool,
    #[arg(required = true, trailing_var_arg = true)]
    command: Vec<String>,
}

pub async fn run() -> Result<()> {
    let cli = Cli::parse();
    configure_color(cli.global.color);

    match cli.command {
        Command::App(command) => run_app_command(&cli.global, command).await,
        Command::Dict(command) => run_dict_command(&cli.global, command).await,
        Command::Container(command) => run_container_command(&cli.global, command).await,
        Command::Billing(command) => run_billing_command(&cli.global, command).await,
        Command::Image(command) => run_image_command(&cli.global, command).await,
        Command::Agent(command) => run_agent_command(&cli.global, command).await,
        Command::Sandbox(command) => run_sandbox_command(&cli.global, command).await,
        Command::Shell(args) => run_shell_command(&cli.global, args).await,
        Command::Queue(command) => run_queue_command(&cli.global, command).await,
        Command::Volume(command) => run_volume_command(&cli.global, command).await,
        Command::Nfs(command) => run_nfs_command(&cli.global, command).await,
        Command::Secret(command) => run_secret_command(&cli.global, command).await,
        Command::Environment(command) => run_environment_command(&cli.global, command).await,
        Command::Profile(command) => run_profile_command(command).await,
        Command::Config(command) => run_config_command(&cli.global, command).await,
        Command::Token(command) => run_token_command(command).await,
        Command::Cluster(command) => run_cluster_command(&cli.global, command).await,
        Command::Tui => tui::run(cli.global.profile.clone(), cli.global.environment.clone()).await,
    }
}

async fn run_agent_command(global: &GlobalArgs, command: AgentCommand) -> Result<()> {
    let (mut client, runtime) =
        context::connect(global.profile.as_deref(), global.environment.as_deref()).await?;
    match command.command {
        AgentSubcommand::Codex(command) => {
            run_agent_codex_command(&mut client, &runtime.environment, command).await
        }
    }
}

async fn run_agent_codex_command(
    client: &mut modal_rs::ModalClient,
    environment: &str,
    command: CodexCommand,
) -> Result<()> {
    match command.command {
        CodexSubcommand::Up(args) => {
            let result = ops::agent::codex_up(
                client,
                environment,
                ops::agent::AgentCodexUpInput {
                    volume_name: args.with_volume,
                    workdir: args.workdir,
                    repo: args.repo,
                    branch: Some(args.branch),
                    timeout_secs: args.timeout,
                    idle_timeout_secs: args.idle_timeout,
                    secret_names: args.secret_names,
                    env: parse_key_values(&args.env)?,
                    pty: args.pty,
                    image_id: args.image_id,
                },
            )
            .await?;
            println!("{} {}", "created".green().bold(), result.sandbox_id);
            println!("workdir {}", result.workdir);
            if let Some(volume_name) = result.volume_name {
                println!("volume {volume_name}");
            }
        }
        CodexSubcommand::Down(args) => {
            let result = ops::agent::codex_down(
                client,
                environment,
                ops::agent::AgentCodexDownInput {
                    sandbox_ids: args.sandbox_ids,
                    cleanup_volume: args.cleanup_volume,
                },
            )
            .await?;
            for sandbox_id in result.terminated_sandbox_ids {
                println!("{} {}", "terminated".yellow().bold(), sandbox_id);
            }
            for volume_name in result.deleted_volume_names {
                println!("{} {}", "deleted volume".yellow().bold(), volume_name);
            }
            for message in result.skipped_cleanup_messages {
                println!("{message}");
            }
        }
        CodexSubcommand::Exec(args) => {
            ops::agent::codex_exec(client, environment, build_agent_codex_task_input(args)?)
                .await?;
        }
        CodexSubcommand::Stream(args) => {
            ops::agent::codex_stream(client, environment, build_agent_codex_stream_input(args)?)
                .await?;
        }
        CodexSubcommand::Spawn(args) => {
            let result = ops::agent::codex_spawn(
                client,
                environment,
                ops::agent::AgentCodexSpawnInput {
                    sandbox_id: args.sandbox_id,
                    prompt: args.prompt,
                    model: args.model,
                    reasoning_effort: args.reasoning_effort,
                    developer_instructions: args.developer_instructions,
                    env: parse_key_values(&args.env)?,
                    secret_names: args.secret_names,
                    timeout_secs: args.timeout,
                    workdir: args.workdir,
                },
            )
            .await?;
            println!("task {}", result.task_id);
        }
        CodexSubcommand::Poll(args) => {
            let result = ops::agent::codex_poll(
                client,
                ops::agent::AgentCodexPollInput {
                    task_id: args.task_id,
                },
            )
            .await?;
            match result.status {
                ops::agent::AgentCodexPollStatus::Pending => {
                    println!("status pending");
                }
                ops::agent::AgentCodexPollStatus::Expired => {
                    println!("status expired");
                }
                ops::agent::AgentCodexPollStatus::Completed => {
                    println!("status completed");
                    if let Some(result) = result.result {
                        if !result.content.is_empty() {
                            println!("{}", result.content);
                        }
                        println!("is_error {}", result.is_error);
                    }
                }
            }
        }
    }
    Ok(())
}

async fn run_image_command(global: &GlobalArgs, command: ImageCommand) -> Result<()> {
    let (mut client, runtime) =
        context::connect(global.profile.as_deref(), global.environment.as_deref()).await?;
    match command.command {
        ImageSubcommand::Build(args) => {
            let base = parse_image_build_base(args.from.as_deref(), args.debian_slim)?;
            let copy_files = args
                .copy_file
                .iter()
                .map(|item| parse_image_copy_spec(item, "--copy-file"))
                .collect::<Result<Vec<_>>>()?;
            let copy_dirs = args
                .copy_dir
                .iter()
                .map(|item| parse_image_copy_spec(item, "--copy-dir"))
                .collect::<Result<Vec<_>>>()?;
            let env_vars = parse_env_assignments(&args.env)?;
            let result = ops::image::build_image(
                &mut client,
                &runtime.environment,
                ImageBuildRecipe {
                    app_name: args.app,
                    base,
                    add_python: args.add_python,
                    apt_packages: args.apt_install,
                    pip_packages: args.pip_install,
                    requirements_path: args.requirements,
                    copy_files,
                    copy_dirs,
                    run_commands: args.run,
                    env_vars,
                    workdir: args.workdir,
                    force_build: args.force_build,
                },
            )
            .await?;
            if args.json {
                print_json(&serde_json::json!({
                    "image_id": result.image_id,
                    "app_id": result.app_id,
                    "app_name": result.app_name,
                    "environment": result.environment
                }))?;
            } else {
                println!("{} {}", "built".green().bold(), result.image_id);
            }
        }
    }
    Ok(())
}

async fn run_app_command(global: &GlobalArgs, command: AppCommand) -> Result<()> {
    let (mut client, runtime) =
        context::connect(global.profile.as_deref(), global.environment.as_deref()).await?;
    match command.command {
        AppSubcommand::List(args) => {
            let apps = ops::list_apps(&mut client, &runtime.environment).await?;
            if args.json {
                print_json(&apps)?;
            } else {
                print_rows(
                    &["Name", "State", "Running", "Description"],
                    apps.iter()
                        .map(|app| {
                            vec![
                                app.name.clone(),
                                style_state(&app.state).to_string(),
                                app.running_tasks.to_string(),
                                app.description.clone().unwrap_or_default(),
                            ]
                        })
                        .collect(),
                );
            }
        }
        AppSubcommand::Logs(args) => {
            let mut cursor = None;
            loop {
                let batch = ops::app_logs_batch(
                    &mut client,
                    &runtime.environment,
                    &args.app,
                    cursor.clone(),
                )
                .await?;
                for entry in batch.entries {
                    println!("{}", entry.message);
                }
                if batch.eof || !args.follow {
                    break;
                }
                cursor = batch.next_cursor;
            }
        }
        AppSubcommand::History(args) => {
            let history = ops::app_history(&mut client, &runtime.environment, &args.app).await?;
            if args.json {
                print_json(&history)?;
            } else {
                print_rows(
                    &["Version", "Tag", "Deployed By", "Rollback"],
                    history
                        .iter()
                        .map(|item| {
                            vec![
                                item.version.to_string(),
                                item.tag.clone().unwrap_or_default(),
                                item.deployed_by.clone().unwrap_or_default(),
                                item.rollback_allowed.to_string(),
                            ]
                        })
                        .collect(),
                );
            }
        }
        AppSubcommand::Rollback(args) => {
            let version = ops::app_rollback(
                &mut client,
                &runtime.environment,
                &args.app,
                args.version.as_deref(),
            )
            .await?;
            if version < 0 {
                println!("{} {}", "rolled back".green().bold(), args.app);
            } else {
                println!(
                    "{} {} {}",
                    "rolled back".green().bold(),
                    args.app,
                    format!("v{version}").cyan()
                );
            }
        }
        AppSubcommand::Dashboard(args) => {
            let url = ops::app_dashboard_url(&mut client, &runtime.environment, &args.app).await?;
            if args.no_open {
                println!("{url}");
            } else {
                webbrowser::open(&url).map_err(|err| anyhow!("failed to open browser: {err}"))?;
                println!("{url}");
            }
        }
        AppSubcommand::Stop(args) => {
            ops::app_stop(&mut client, &runtime.environment, &args.app).await?;
            println!("{} {}", "stopped".yellow().bold(), args.app);
        }
    }
    Ok(())
}

async fn run_shell_command(global: &GlobalArgs, args: ShellArgs) -> Result<()> {
    let (mut client, runtime) =
        context::connect(global.profile.as_deref(), global.environment.as_deref()).await?;
    let launch = ShellLaunchOptions {
        app_name: args.app,
        sandbox_name: args.name,
        image_id: args.image_id,
        from: args.from,
        debian_slim: args.debian_slim,
        apt_packages: args.apt_packages,
        run_commands: args.run_commands,
        secret_names: args.secret_names,
        volume_mounts: args.volume_mounts,
        env: parse_key_values(&args.env)?,
        workdir: args.workdir,
        cpu_milli: args.cpu_milli,
        memory_mb: args.memory_mb,
        gpu_type: args.gpu_type,
        cloud_provider: args.cloud_provider,
        regions: args.regions,
        local_files: args.local_files,
        local_mount_path: args.local_mount_path,
    };
    let flow = build_shell_flow_request(
        args.reference,
        args.cmd,
        args.pty,
        args.task_wait_timeout_secs,
        launch,
    )?;
    run_shell_flow(&mut client, &runtime.environment, flow).await
}

fn build_shell_flow_request(
    reference: Option<String>,
    cmd: Option<String>,
    pty: bool,
    task_wait_timeout_secs: f32,
    launch: ShellLaunchOptions,
) -> Result<ShellFlowRequest> {
    let (command, cmd_provided) = parse_shell_command(cmd.as_deref())?;
    Ok(ShellFlowRequest {
        reference,
        command,
        cmd_provided,
        pty,
        task_wait_timeout_secs,
        launch,
    })
}

fn build_agent_codex_task_input(
    args: AgentCodexExecArgs,
) -> Result<ops::agent::AgentCodexTaskInput> {
    Ok(ops::agent::AgentCodexTaskInput {
        sandbox_id: args.sandbox_id,
        prompt: args.prompt,
        model: args.model,
        reasoning_effort: args.reasoning_effort,
        developer_instructions: args.developer_instructions,
        env: parse_key_values(&args.env)?,
        secret_names: args.secret_names,
        timeout_secs: args.timeout,
        workdir: args.workdir,
    })
}

fn build_agent_codex_stream_input(
    args: AgentCodexStreamArgs,
) -> Result<ops::agent::AgentCodexTaskInput> {
    Ok(ops::agent::AgentCodexTaskInput {
        sandbox_id: args.sandbox_id,
        prompt: args.prompt,
        model: args.model,
        reasoning_effort: args.reasoning_effort,
        developer_instructions: args.developer_instructions,
        env: parse_key_values(&args.env)?,
        secret_names: args.secret_names,
        timeout_secs: args.timeout,
        workdir: args.workdir,
    })
}

async fn run_dict_command(global: &GlobalArgs, command: DictCommand) -> Result<()> {
    let (mut client, runtime) =
        context::connect(global.profile.as_deref(), global.environment.as_deref()).await?;
    match command.command {
        DictSubcommand::Create(args) => {
            let dict_id = ops::create_dict(&mut client, &runtime.environment, &args.name).await?;
            println!("{} {}", "created".green().bold(), dict_id);
        }
        DictSubcommand::List(args) => {
            let dicts = ops::list_dicts(&mut client, &runtime.environment).await?;
            if args.json {
                print_json(&dicts)?;
            } else {
                print_rows(
                    &["Name", "ID", "Created By"],
                    dicts
                        .iter()
                        .map(|dict| {
                            vec![
                                dict.name.clone().unwrap_or_default(),
                                dict.id.clone(),
                                dict.created_by.clone().unwrap_or_default(),
                            ]
                        })
                        .collect(),
                );
            }
        }
        DictSubcommand::Clear(args) => {
            if !args.yes
                && !confirm_action(&format!(
                    "Clear all contents of modal.Dict '{}'? [y/N]: ",
                    args.name
                ))?
            {
                println!("{}", "aborted".dimmed());
                return Ok(());
            }
            ops::clear_dict(&mut client, &runtime.environment, &args.name).await?;
            println!("{} {}", "cleared".yellow().bold(), args.name);
        }
        DictSubcommand::Delete(args) => {
            if !args.yes
                && !confirm_action(&format!(
                    "Delete modal.Dict '{}' and all contents? [y/N]: ",
                    args.name
                ))?
            {
                println!("{}", "aborted".dimmed());
                return Ok(());
            }
            ops::delete_dict(
                &mut client,
                &runtime.environment,
                &args.name,
                args.allow_missing,
            )
            .await?;
            println!("{} {}", "deleted".yellow().bold(), args.name);
        }
        DictSubcommand::Get(args) => {
            let value =
                ops::dict_get(&mut client, &runtime.environment, &args.name, &args.key).await?;
            if args.json {
                print_json(&value)?;
            } else if let Some(value) = value {
                println!("{}", format_dict_value(&value, false));
            } else {
                println!("{}", "null".dimmed());
            }
        }
        DictSubcommand::Items(args) => {
            let items = ops::dict_items(&mut client, &runtime.environment, &args.name).await?;
            let limit = if args.all {
                usize::MAX
            } else {
                args.n.unwrap_or(20)
            };
            let truncated = !args.all && items.len() > limit;
            if args.json {
                let mut selected = items.into_iter().take(limit).collect::<Vec<_>>();
                if truncated {
                    selected.push(ops::DictItem {
                        key: Value::String("...".to_string()),
                        value: Value::String("...".to_string()),
                    });
                }
                print_json(&selected)?;
            } else {
                let mut rows = items
                    .into_iter()
                    .take(limit)
                    .map(|item| {
                        vec![
                            format_dict_value(&item.key, args.repr),
                            format_dict_value(&item.value, args.repr),
                        ]
                    })
                    .collect::<Vec<_>>();
                if truncated {
                    rows.push(vec!["...".to_string(), "...".to_string()]);
                }
                print_rows(&["Key", "Value"], rows);
            }
        }
    }
    Ok(())
}

async fn run_container_command(global: &GlobalArgs, command: ContainerCommand) -> Result<()> {
    let (mut client, runtime) =
        context::connect(global.profile.as_deref(), global.environment.as_deref()).await?;
    match command.command {
        ContainerSubcommand::List(args) => {
            let mut containers = ops::list_containers(&mut client, &runtime.environment).await?;
            containers.sort_by(|a, b| {
                b.started_at
                    .unwrap_or_default()
                    .total_cmp(&a.started_at.unwrap_or_default())
            });
            if args.json {
                print_json(&containers)?;
            } else {
                print_rows(
                    &["Container ID", "App ID", "App Name", "Started At"],
                    containers
                        .iter()
                        .map(|container| {
                            vec![
                                container.task_id.clone(),
                                container.app_id.clone(),
                                container.app_description.clone().unwrap_or_default(),
                                container
                                    .started_at
                                    .map(|value| format!("{value:.3}"))
                                    .unwrap_or_else(|| "pending".to_string()),
                            ]
                        })
                        .collect(),
                );
            }
        }
        ContainerSubcommand::Logs(args) => {
            let mut cursor = None;
            loop {
                let batch = ops::container_logs_batch(
                    &mut client,
                    &runtime.environment,
                    &args.id,
                    cursor.clone(),
                )
                .await?;
                for entry in batch.entries {
                    if args.timestamps {
                        println!("[{:.3}] {}", entry.timestamp, entry.message);
                    } else {
                        println!("{}", entry.message);
                    }
                }
                if batch.eof || !args.follow {
                    break;
                }
                cursor = batch.next_cursor;
            }
        }
        ContainerSubcommand::Exec(args) => {
            let result = ops::container_exec(&mut client, &args.id, args.command, args.pty).await?;
            for line in result.lines {
                if line.file_descriptor == "Stderr" {
                    eprint!("{}", line.message);
                } else {
                    print!("{}", line.message);
                }
            }
            if result.exit_code != 0 {
                return Err(anyhow!(
                    "container exec exited with status {}",
                    result.exit_code
                ));
            }
        }
        ContainerSubcommand::Stop(args) => {
            ops::stop_container(&mut client, &args.id).await?;
            println!("{} {}", "stopped".yellow().bold(), args.id);
        }
    }
    Ok(())
}

async fn run_billing_command(global: &GlobalArgs, command: BillingCommand) -> Result<()> {
    let (mut client, _runtime) =
        context::connect(global.profile.as_deref(), global.environment.as_deref()).await?;
    match command.command {
        BillingSubcommand::Report(args) => {
            let report =
                ops::workspace_billing_report(&mut client, args.resolution.as_deref(), &args.tags)
                    .await?;
            if args.json {
                print_json(&report)?;
            } else {
                print_rows(
                    &[
                        "Object",
                        "Description",
                        "Environment",
                        "Interval",
                        "Cost",
                        "Tags",
                    ],
                    report
                        .iter()
                        .map(|entry| {
                            vec![
                                entry.object_id.clone(),
                                entry.description.clone(),
                                entry.environment_name.clone(),
                                entry
                                    .interval_unix_secs
                                    .map(|value| value.to_string())
                                    .unwrap_or_default(),
                                entry.cost.clone(),
                                format_tags(&entry.tags),
                            ]
                        })
                        .collect(),
                );
            }
        }
    }
    Ok(())
}

async fn run_cluster_command(global: &GlobalArgs, command: ClusterCommand) -> Result<()> {
    let (mut client, runtime) =
        context::connect(global.profile.as_deref(), global.environment.as_deref()).await?;
    match command.command {
        ClusterSubcommand::List(args) => {
            let mut clusters = ops::list_clusters(&mut client, &runtime.environment).await?;
            clusters.sort_by(|a, b| {
                b.started_at
                    .unwrap_or_default()
                    .total_cmp(&a.started_at.unwrap_or_default())
            });
            if args.json {
                print_json(&clusters)?;
            } else {
                print_rows(
                    &["Cluster ID", "App ID", "Nodes", "Started At"],
                    clusters
                        .iter()
                        .map(|cluster| {
                            vec![
                                cluster.cluster_id.clone(),
                                cluster.app_id.clone(),
                                cluster.task_ids.len().to_string(),
                                cluster
                                    .started_at
                                    .map(|value| format!("{value:.3}"))
                                    .unwrap_or_else(|| "pending".to_string()),
                            ]
                        })
                        .collect(),
                );
            }
        }
        ClusterSubcommand::Exec(args) => {
            let result = ops::cluster_exec(
                &mut client,
                &args.cluster_id,
                args.rank,
                args.command,
                args.pty,
            )
            .await?;
            for line in result.lines {
                if line.file_descriptor == "Stderr" {
                    eprint!("{}", line.message);
                } else {
                    print!("{}", line.message);
                }
            }
            if result.exit_code != 0 {
                return Err(anyhow!(
                    "cluster exec exited with status {}",
                    result.exit_code
                ));
            }
        }
    }
    Ok(())
}

async fn run_sandbox_command(global: &GlobalArgs, command: SandboxCommand) -> Result<()> {
    let (mut client, runtime) =
        context::connect(global.profile.as_deref(), global.environment.as_deref()).await?;
    match command.command {
        SandboxSubcommand::List(args) => {
            let sandboxes =
                ops::list_sandboxes(&mut client, &runtime.environment, args.include_finished)
                    .await?;
            let active_sandboxes = if args.include_finished {
                ops::list_sandboxes(&mut client, &runtime.environment, false).await?
            } else {
                sandboxes.clone()
            };
            let active_sandbox_count = active_sandboxes.len();

            let managed_ids = ops::list_managed_modal_sandbox_ids()?;
            if active_sandbox_count == 0 {
                if !managed_ids.is_empty() {
                    ops::cleanup_modal_sandbox_ssh_entries()?;
                }
            } else {
                let active_ids = active_sandboxes
                    .iter()
                    .map(|sandbox| sandbox.id.clone())
                    .collect::<std::collections::HashSet<_>>();
                for managed_id in managed_ids {
                    if !active_ids.contains(&managed_id) {
                        let _ = ops::remove_modal_sandbox_ssh_entry(&managed_id)?;
                    }
                }
            }
            if args.json {
                print_json(&sandboxes)?;
            } else {
                print_rows(
                    &["ID", "Name", "Task", "Image"],
                    sandboxes
                        .iter()
                        .map(|sandbox| {
                            vec![
                                sandbox.id.clone(),
                                sandbox.name.clone().unwrap_or_default(),
                                sandbox.task_id.clone().unwrap_or_default(),
                                sandbox.image_id.clone().unwrap_or_default(),
                            ]
                        })
                        .collect(),
                );
            }
        }
        SandboxSubcommand::Create(args) => {
            let sandbox_id = ops::create_sandbox(
                &mut client,
                &runtime.environment,
                ops::SandboxCreateInput {
                    app_name: args.app,
                    image_id: args.image_id,
                    name: args.name,
                    encrypted_ports: args.encrypted_ports,
                    unencrypted_ports: args.unencrypted_ports,
                    h2_ports: args.h2_ports,
                    secret_names: args.secret_names,
                    ensure_ssh_port: !args.pubkey_sources.is_empty(),
                },
            )
            .await?;
            println!("{} {}", "created".green().bold(), sandbox_id);

            if !args.pubkey_sources.is_empty() {
                let env_keys = args.env_keys.clone();
                let ssh_info = ops::sandbox_ssh_info(
                    &mut client,
                    &sandbox_id,
                    ops::SandboxSshInput {
                        pubkey_sources: args.pubkey_sources,
                        env_keys: env_keys.clone(),
                        identity_file: args.identity_file.clone(),
                        use_default_pubkey_sources: false,
                    },
                )
                .await?;
                let identity_file = ops::resolve_ssh_identity_file(args.identity_file.as_deref());
                let command = ops::format_ssh_connection_command_with_options(
                    &ssh_info,
                    &env_keys,
                    identity_file.as_deref(),
                );
                println!("{command}");
            }
        }
        SandboxSubcommand::Terminate(args) => {
            if args.all {
                let sandboxes =
                    ops::list_sandboxes(&mut client, &runtime.environment, false).await?;
                if sandboxes.is_empty() {
                    println!("{}", "no running sandboxes".dimmed());
                } else {
                    let mut terminated = 0usize;
                    for sandbox in sandboxes {
                        ops::terminate_sandbox(&mut client, &sandbox.id).await?;
                        let _ = ops::remove_modal_sandbox_ssh_entry(&sandbox.id)?;
                        terminated += 1;
                    }
                    println!("{} {}", "terminated".yellow().bold(), terminated);
                }
            } else if let Some(id) = args.id {
                ops::terminate_sandbox(&mut client, &id).await?;
                let _ = ops::remove_modal_sandbox_ssh_entry(&id)?;
                println!("{} {}", "terminated".yellow().bold(), id);
            } else {
                return Err(anyhow!("provide a sandbox id or --all"));
            }
        }
        SandboxSubcommand::Tunnels(args) => {
            let ssh_info = ops::sandbox_ssh_info(
                &mut client,
                &args.id,
                ops::SandboxSshInput {
                    pubkey_sources: args.pubkey_sources,
                    env_keys: args.env_keys.clone(),
                    identity_file: args.identity_file.clone(),
                    use_default_pubkey_sources: false,
                },
            )
            .await?;
            let identity_file = ops::resolve_ssh_identity_file(args.identity_file.as_deref());
            if !args.no_add_ssh_config {
                ops::upsert_modal_sandbox_ssh_entry(
                    &args.id,
                    &ssh_info,
                    identity_file.as_deref(),
                    &args.env_keys,
                )?;
            }
            let command = ops::format_ssh_connection_command_with_options(
                &ssh_info,
                &args.env_keys,
                identity_file.as_deref(),
            );
            println!("{command}");

            let tunnels = ops::sandbox_tunnels(&mut client, &args.id, args.timeout_secs).await?;
            print_rows(
                &["Port", "Socket"],
                tunnels
                    .iter()
                    .map(|tunnel| {
                        let host = tunnel
                            .unencrypted_host
                            .clone()
                            .unwrap_or_else(|| tunnel.host.clone());
                        let port = tunnel.unencrypted_port.unwrap_or(tunnel.port);
                        vec![tunnel.container_port.to_string(), format!("{host}:{port}")]
                    })
                    .collect(),
            );
        }
        SandboxSubcommand::Shell(args) => {
            let flow = build_shell_flow_request(
                Some(args.id),
                args.cmd,
                args.pty,
                args.task_wait_timeout_secs,
                ShellLaunchOptions::default(),
            )?;
            run_shell_flow(&mut client, &runtime.environment, flow).await?;
        }
        SandboxSubcommand::Ssh(args) => {
            let ssh_info = ops::sandbox_ssh_info(
                &mut client,
                &args.id,
                ops::SandboxSshInput {
                    pubkey_sources: args.pubkey_sources,
                    env_keys: args.env_keys.clone(),
                    identity_file: args.identity_file.clone(),
                    use_default_pubkey_sources: true,
                },
            )
            .await?;
            let identity_file = ops::resolve_ssh_identity_file(args.identity_file.as_deref());
            if args.add_ssh_config {
                ops::upsert_modal_sandbox_ssh_entry(
                    &args.id,
                    &ssh_info,
                    identity_file.as_deref(),
                    &args.env_keys,
                )?;
            }
            let command = ops::format_ssh_connection_command_with_options(
                &ssh_info,
                &args.env_keys,
                identity_file.as_deref(),
            );
            println!("{command}");
        }
        SandboxSubcommand::Fs(command) => match command.command {
            SandboxFsSubcommand::Ls(args) => {
                let entries = ops::sandbox_fs_ls(&mut client, &args.sandbox_id, &args.path).await?;
                if args.json {
                    print_json(&entries)?;
                } else {
                    print_rows(
                        &["Path"],
                        entries.into_iter().map(|path| vec![path]).collect(),
                    );
                }
            }
            SandboxFsSubcommand::Get(args) => {
                ops::sandbox_fs_get(
                    &mut client,
                    &args.sandbox_id,
                    &args.remote_path,
                    &args.local_destination,
                    args.zip,
                    args.force,
                )
                .await?;
                if args.local_destination.as_os_str() != "-" {
                    println!(
                        "{} {}",
                        "downloaded".green().bold(),
                        args.local_destination.display()
                    );
                }
            }
            SandboxFsSubcommand::Put(args) => {
                ops::sandbox_fs_put(
                    &mut client,
                    &args.sandbox_id,
                    &args.local_path,
                    &args.remote_path,
                    args.force,
                )
                .await?;
                println!(
                    "{} {}",
                    "uploaded".green().bold(),
                    args.local_path.display()
                );
            }
            SandboxFsSubcommand::Rm(args) => {
                ops::sandbox_fs_rm(
                    &mut client,
                    &args.sandbox_id,
                    &args.remote_path,
                    args.recursive,
                )
                .await?;
                println!("{} {}", "removed".yellow().bold(), args.remote_path);
            }
            SandboxFsSubcommand::Mkdir(args) => {
                ops::sandbox_fs_mkdir(
                    &mut client,
                    &args.sandbox_id,
                    &args.remote_path,
                    args.parents,
                )
                .await?;
                println!("{} {}", "created".green().bold(), args.remote_path);
            }
        },
    }
    Ok(())
}

async fn run_queue_command(global: &GlobalArgs, command: QueueCommand) -> Result<()> {
    let (mut client, runtime) =
        context::connect(global.profile.as_deref(), global.environment.as_deref()).await?;
    match command.command {
        QueueSubcommand::List(args) => {
            let queues = ops::list_queues(&mut client, &runtime.environment).await?;
            if args.json {
                print_json(&queues)?;
            } else {
                print_rows(
                    &["Name", "Partitions", "Total", "Created By"],
                    queues
                        .iter()
                        .map(|queue| {
                            vec![
                                queue.name.clone().unwrap_or_else(|| queue.id.clone()),
                                queue.num_partitions.to_string(),
                                queue.total_size.to_string(),
                                queue.created_by.clone().unwrap_or_default(),
                            ]
                        })
                        .collect(),
                );
            }
        }
        QueueSubcommand::Create(args) => {
            let queue_id = ops::create_queue(&mut client, &runtime.environment, &args.name).await?;
            println!("{} {}", "created".green().bold(), queue_id);
        }
        QueueSubcommand::Delete(args) => {
            ops::delete_queue(&mut client, &runtime.environment, &args.name).await?;
            println!("{} {}", "deleted".yellow().bold(), args.name);
        }
        QueueSubcommand::Clear(args) => {
            ops::clear_queue(
                &mut client,
                &runtime.environment,
                &args.name,
                args.partition.as_deref(),
                args.all,
            )
            .await?;
            println!("{} {}", "cleared".yellow().bold(), args.name);
        }
        QueueSubcommand::Peek(args) => {
            let items = ops::queue_peek(
                &mut client,
                &runtime.environment,
                &args.name,
                args.n.unwrap_or(1),
                args.partition.as_deref(),
            )
            .await?;
            if args.json {
                print_json(&items)?;
            } else {
                for item in items {
                    println!("{}", serde_json::to_string_pretty(&item)?);
                }
            }
        }
        QueueSubcommand::Len(args) => {
            let len = ops::queue_len(
                &mut client,
                &runtime.environment,
                &args.name,
                args.partition.as_deref(),
                args.total,
            )
            .await?;
            println!("{len}");
        }
        QueueSubcommand::Get(args) => {
            let item = ops::queue_get(
                &mut client,
                &runtime.environment,
                &args.name,
                args.partition.as_deref(),
                args.blocking,
                args.timeout_secs,
            )
            .await?;
            match item {
                Some(item) if args.json => print_json(&item)?,
                Some(item) => println!("{}", serde_json::to_string_pretty(&item)?),
                None => println!("{}", "null".dimmed()),
            }
        }
        QueueSubcommand::Put(args) => {
            let value: Value = serde_json::from_str(&args.value)
                .map_err(|err| anyhow!("queue payload must be valid JSON: {err}"))?;
            ops::queue_put(
                &mut client,
                &runtime.environment,
                &args.name,
                &value,
                args.partition.as_deref(),
            )
            .await?;
            println!("{} {}", "enqueued".green().bold(), args.name);
        }
    }
    Ok(())
}

async fn run_volume_command(global: &GlobalArgs, command: VolumeCommand) -> Result<()> {
    let (mut client, runtime) =
        context::connect(global.profile.as_deref(), global.environment.as_deref()).await?;
    match command.command {
        VolumeSubcommand::Create(args) => {
            let volume_id = ops::create_volume(
                &mut client,
                &runtime.environment,
                &args.name,
                args.allow_existing,
            )
            .await?;
            println!("{} {}", "created".green().bold(), volume_id);
        }
        VolumeSubcommand::Delete(args) => {
            ops::delete_volume(&mut client, &runtime.environment, &args.name).await?;
            println!("{} {}", "deleted".yellow().bold(), args.name);
        }
        VolumeSubcommand::Rename(args) => {
            let renamed = ops::rename_volume(
                &mut client,
                &runtime.environment,
                &args.name,
                &args.new_name,
            )
            .await?;
            println!("{} {}", "renamed".green().bold(), renamed);
        }
        VolumeSubcommand::List(args) => {
            let volumes = ops::list_volumes(&mut client, &runtime.environment).await?;
            if args.json {
                print_json(&volumes)?;
            } else {
                print_rows(
                    &["Name", "ID", "Version"],
                    volumes
                        .iter()
                        .map(|volume| {
                            vec![
                                volume.name.clone().unwrap_or_default(),
                                volume.id.clone(),
                                volume.version.clone().unwrap_or_default(),
                            ]
                        })
                        .collect(),
                );
            }
        }
        VolumeSubcommand::Ls(args) => {
            let entries = ops::volume_ls(
                &mut client,
                &runtime.environment,
                &args.name,
                args.path.as_deref().unwrap_or("/"),
                args.recursive,
            )
            .await?;
            if args.json {
                print_json(
                    &entries
                        .iter()
                        .map(|entry| {
                            serde_json::json!({
                                "path": entry.path,
                                "file_type": format!("{:?}", entry.file_type),
                                "mtime": entry.mtime,
                                "size": entry.size,
                            })
                        })
                        .collect::<Vec<_>>(),
                )?;
            } else {
                print_rows(
                    &["Path", "Type", "Size"],
                    entries
                        .iter()
                        .map(|entry| {
                            vec![
                                entry.path.clone(),
                                format!("{:?}", entry.file_type),
                                entry.size.to_string(),
                            ]
                        })
                        .collect(),
                );
            }
        }
        VolumeSubcommand::Get(args) => {
            ops::volume_get(
                &mut client,
                &runtime.environment,
                &args.name,
                &args.remote_path,
                &args.local_destination,
                args.zip,
                args.force,
            )
            .await?;
            if args.local_destination.as_os_str() != "-" {
                println!(
                    "{} {}",
                    "downloaded".green().bold(),
                    args.local_destination.display()
                );
            }
        }
        VolumeSubcommand::Put(args) => {
            ops::volume_put(
                &mut client,
                &runtime.environment,
                &args.name,
                &args.local_path,
                &args.remote_path,
                args.force,
            )
            .await?;
            println!(
                "{} {}",
                "uploaded".green().bold(),
                args.local_path.display()
            );
        }
        VolumeSubcommand::Rm(args) => {
            ops::volume_rm(
                &mut client,
                &runtime.environment,
                &args.name,
                &args.remote_path,
                args.recursive,
            )
            .await?;
            println!("{} {}", "removed".yellow().bold(), args.remote_path);
        }
        VolumeSubcommand::Cp(args) => {
            let (dst, src) = args.paths.split_last().ok_or_else(|| {
                anyhow!("volume cp requires at least one source and one destination")
            })?;
            ops::volume_cp(
                &mut client,
                &runtime.environment,
                &args.name,
                src.to_vec(),
                dst.clone(),
                args.recursive,
            )
            .await?;
            println!("{} {}", "copied".green().bold(), args.name);
        }
    }
    Ok(())
}

async fn run_nfs_command(global: &GlobalArgs, command: NfsCommand) -> Result<()> {
    let (mut client, runtime) =
        context::connect(global.profile.as_deref(), global.environment.as_deref()).await?;
    match command.command {
        NfsSubcommand::Create(args) => {
            let nfs_id = ops::create_network_file_system(
                &mut client,
                &runtime.environment,
                &args.name,
                args.allow_existing,
            )
            .await?;
            println!("{} {}", "created".green().bold(), nfs_id);
        }
        NfsSubcommand::Delete(args) => {
            ops::delete_network_file_system(&mut client, &runtime.environment, &args.name).await?;
            println!("{} {}", "deleted".yellow().bold(), args.name);
        }
        NfsSubcommand::List(args) => {
            let file_systems =
                ops::list_network_file_systems(&mut client, &runtime.environment).await?;
            if args.json {
                print_json(&file_systems)?;
            } else {
                print_rows(
                    &["Name", "ID", "Provider"],
                    file_systems
                        .iter()
                        .map(|item| {
                            vec![
                                item.name.clone().unwrap_or_default(),
                                item.id.clone(),
                                item.cloud_provider.clone(),
                            ]
                        })
                        .collect(),
                );
            }
        }
        NfsSubcommand::Ls(args) => {
            let entries = ops::nfs_ls(
                &mut client,
                &runtime.environment,
                &args.name,
                args.path.as_deref().unwrap_or("/"),
            )
            .await?;
            if args.json {
                print_json(
                    &entries
                        .iter()
                        .map(|entry| {
                            serde_json::json!({
                                "path": entry.path,
                                "file_type": format!("{:?}", entry.file_type),
                                "mtime": entry.mtime,
                                "size": entry.size,
                            })
                        })
                        .collect::<Vec<_>>(),
                )?;
            } else {
                print_rows(
                    &["Path", "Type", "Size"],
                    entries
                        .iter()
                        .map(|entry| {
                            vec![
                                entry.path.clone(),
                                format!("{:?}", entry.file_type),
                                entry.size.to_string(),
                            ]
                        })
                        .collect(),
                );
            }
        }
        NfsSubcommand::Get(args) => {
            ops::nfs_get(
                &mut client,
                &runtime.environment,
                &args.name,
                &args.remote_path,
                &args.local_destination,
                args.zip,
                args.force,
            )
            .await?;
            if args.local_destination.as_os_str() != "-" {
                println!(
                    "{} {}",
                    "downloaded".green().bold(),
                    args.local_destination.display()
                );
            }
        }
        NfsSubcommand::Put(args) => {
            ops::nfs_put(
                &mut client,
                &runtime.environment,
                &args.name,
                &args.local_path,
                &args.remote_path,
            )
            .await?;
            println!(
                "{} {}",
                "uploaded".green().bold(),
                args.local_path.display()
            );
        }
        NfsSubcommand::Rm(args) => {
            ops::nfs_rm(
                &mut client,
                &runtime.environment,
                &args.name,
                &args.remote_path,
                args.recursive,
            )
            .await?;
            println!("{} {}", "removed".yellow().bold(), args.remote_path);
        }
    }
    Ok(())
}

async fn run_secret_command(global: &GlobalArgs, command: SecretCommand) -> Result<()> {
    let (mut client, runtime) =
        context::connect(global.profile.as_deref(), global.environment.as_deref()).await?;
    match command.command {
        SecretSubcommand::List(args) => {
            let secrets = ops::list_secrets(&mut client, &runtime.environment).await?;
            if args.json {
                print_json(&secrets)?;
            } else {
                print_rows(
                    &["Name", "ID", "Created By"],
                    secrets
                        .iter()
                        .map(|secret| {
                            vec![
                                secret.name.clone().unwrap_or_default(),
                                secret.id.clone(),
                                secret.created_by.clone().unwrap_or_default(),
                            ]
                        })
                        .collect(),
                );
            }
        }
        SecretSubcommand::Create(args) => {
            let values = parse_key_values(&args.keyvalues)?;
            let secret_id =
                ops::create_secret(&mut client, &runtime.environment, &args.name, values).await?;
            println!("{} {}", "created".green().bold(), secret_id);
        }
        SecretSubcommand::Delete(args) => {
            ops::delete_secret(&mut client, &runtime.environment, &args.name).await?;
            println!("{} {}", "deleted".yellow().bold(), args.name);
        }
    }
    Ok(())
}

async fn run_environment_command(global: &GlobalArgs, command: EnvironmentCommand) -> Result<()> {
    let (mut client, _runtime) =
        context::connect(global.profile.as_deref(), global.environment.as_deref()).await?;
    match command.command {
        EnvironmentSubcommand::List(args) => {
            let environments = ops::list_environments(&mut client).await?;
            if args.json {
                print_json(&environments)?;
            } else {
                print_rows(
                    &["Name", "Default", "Managed", "Webhook"],
                    environments
                        .iter()
                        .map(|env| {
                            vec![
                                env.name.clone(),
                                env.is_default.to_string(),
                                env.is_managed.to_string(),
                                env.webhook_suffix.clone().unwrap_or_default(),
                            ]
                        })
                        .collect(),
                );
            }
        }
        EnvironmentSubcommand::Create(args) => {
            ops::create_environment(&mut client, &args.name).await?;
            println!("{} {}", "created".green().bold(), args.name);
        }
        EnvironmentSubcommand::Update(args) => {
            let env = ops::update_environment(
                &mut client,
                &args.current_name,
                args.name.as_deref(),
                args.webhook_suffix.as_deref(),
            )
            .await?;
            println!("{} {}", "updated".green().bold(), env.name);
        }
        EnvironmentSubcommand::Delete(args) => {
            ops::delete_environment(&mut client, &args.name).await?;
            println!("{} {}", "deleted".yellow().bold(), args.name);
        }
    }
    Ok(())
}

async fn run_profile_command(command: ProfileCommand) -> Result<()> {
    match command.command {
        ProfileSubcommand::Current => println!("{}", auth_config::profile_current()?),
        ProfileSubcommand::Activate(args) => {
            auth_config::profile_activate(&args.profile)?;
            println!("{} {}", "active profile:".green().bold(), args.profile);
        }
        ProfileSubcommand::List(args) => {
            let profiles = auth_config::profile_list().await?;
            if args.json {
                print_json(&profiles)?;
            } else {
                print_rows(
                    &["Profile", "Workspace", "Active"],
                    profiles
                        .iter()
                        .map(|profile| {
                            vec![
                                profile.name.clone(),
                                profile.workspace.clone(),
                                profile.active.to_string(),
                            ]
                        })
                        .collect(),
                );
            }
        }
    }
    Ok(())
}

async fn run_config_command(global: &GlobalArgs, command: ConfigCommand) -> Result<()> {
    match command.command {
        ConfigSubcommand::Show(args) => {
            let value = auth_config::config_show(global.profile.as_deref(), args.redact)?;
            print_json(&value)?;
        }
        ConfigSubcommand::SetEnvironment(args) => {
            auth_config::config_set_environment(&args.name)?;
            println!("{} {}", "default environment:".green().bold(), args.name);
        }
    }
    Ok(())
}

async fn run_token_command(command: TokenCommand) -> Result<()> {
    match command.command {
        TokenSubcommand::Info => {
            let info = auth_config::token_info(None).await?;
            print_json(&info)?;
        }
        TokenSubcommand::Set(args) => {
            let token_id = args.token_id.unwrap_or(prompt("Token ID: ")?);
            let token_secret = args.token_secret.unwrap_or(prompt("Token secret: ")?);
            let result = auth_config::token_set(
                &token_id,
                &token_secret,
                args.profile.as_deref(),
                args.activate,
                args.verify,
            )
            .await?;
            print_json(&result)?;
        }
        TokenSubcommand::New(args) => {
            let (flow, result) = auth_config::token_new(
                args.profile.as_deref(),
                args.activate,
                args.verify,
                args.source.as_deref(),
            )
            .await?;
            println!("{} {}", "Open:".cyan().bold(), flow.web_url);
            if !flow.code.is_empty() {
                println!("{} {}", "Code:".cyan().bold(), flow.code);
            }
            print_json(&result)?;
        }
    }
    Ok(())
}

fn configure_color(mode: ColorMode) {
    let enable = match mode {
        ColorMode::Always => true,
        ColorMode::Never => false,
        ColorMode::Auto => io::stdout().is_terminal(),
    };
    colored::control::set_override(enable);
}

fn confirm_action(label: &str) -> Result<bool> {
    print!("{label}");
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    let normalized = line.trim().to_ascii_lowercase();
    Ok(normalized == "y" || normalized == "yes")
}

fn format_dict_value(value: &Value, repr: bool) -> String {
    let rendered = if repr {
        format!("{value:?}")
    } else if let Some(text) = value.as_str() {
        text.to_string()
    } else {
        value.to_string()
    };
    truncate_for_display(rendered, 80)
}

fn truncate_for_display(value: String, max_chars: usize) -> String {
    let mut chars = value.chars();
    let mut output = String::new();
    for _ in 0..max_chars {
        let Some(ch) = chars.next() else {
            return value;
        };
        output.push(ch);
    }
    if chars.next().is_some() {
        output.push_str("...");
        output
    } else {
        value
    }
}

fn format_tags(tags: &HashMap<String, String>) -> String {
    if tags.is_empty() {
        return String::new();
    }
    let mut entries = tags
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>();
    entries.sort();
    entries.join(",")
}

fn print_rows(headers: &[&str], rows: Vec<Vec<String>>) {
    let mut widths = headers
        .iter()
        .map(|header| header.len())
        .collect::<Vec<_>>();
    for row in &rows {
        for (index, cell) in row.iter().enumerate() {
            if let Some(width) = widths.get_mut(index) {
                *width = (*width).max(cell.len());
            }
        }
    }

    let header_line = headers
        .iter()
        .enumerate()
        .map(|(index, header)| format!("{:<width$}", header.cyan().bold(), width = widths[index]))
        .collect::<Vec<_>>()
        .join("  ");
    println!("{header_line}");
    for row in rows {
        let line = row
            .iter()
            .enumerate()
            .map(|(index, cell)| format!("{:<width$}", cell, width = widths[index]))
            .collect::<Vec<_>>()
            .join("  ");
        println!("{line}");
    }
}

fn style_state(state: &str) -> colored::ColoredString {
    match state {
        "Deployed" | "deployed" => state.green(),
        "Stopped" | "stopped" => state.yellow(),
        "Detached" | "detached" => state.cyan(),
        "Disabled" | "disabled" => state.red(),
        _ => state.normal(),
    }
}

fn print_json(value: &impl serde::Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

fn prompt(label: &str) -> Result<String> {
    print!("{label}");
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    let value = line.trim().to_string();
    if value.is_empty() {
        return Err(anyhow!("input cannot be empty"));
    }
    Ok(value)
}

fn parse_key_values(items: &[String]) -> Result<HashMap<String, String>> {
    let mut values = HashMap::new();
    for item in items {
        let Some((key, value)) = item.split_once('=') else {
            return Err(anyhow!("expected KEY=VALUE, got '{}'", item));
        };
        if key.trim().is_empty() {
            return Err(anyhow!("keys cannot be empty"));
        }
        values.insert(key.to_string(), value.to_string());
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::{
        AppSubcommand, BillingSubcommand, Cli, ClusterSubcommand, CodexSubcommand, Command,
        ContainerSubcommand, DictSubcommand, ImageSubcommand, NfsSubcommand, QueueSubcommand,
        SandboxFsSubcommand, SandboxSubcommand, SandboxTerminateArgs, VolumeSubcommand,
    };
    use clap::Parser;

    #[test]
    fn parses_sandbox_create() {
        let cli = Cli::parse_from([
            "modalrs",
            "--environment",
            "dev",
            "sandbox",
            "create",
            "--app",
            "demo",
            "--image-id",
            "im-123",
        ]);
        let Command::Sandbox(command) = cli.command else {
            panic!("expected sandbox command");
        };
        assert!(matches!(command.command, SandboxSubcommand::Create(_)));
    }

    #[test]
    fn parses_queue_put() {
        let cli = Cli::parse_from(["modalrs", "queue", "put", "jobs", r#"{"ok":true}"#]);
        let Command::Queue(command) = cli.command else {
            panic!("expected queue command");
        };
        assert!(matches!(command.command, QueueSubcommand::Put(_)));
    }

    #[test]
    fn parses_top_level_shell_attach() {
        let cli = Cli::parse_from([
            "modalrs",
            "shell",
            "sb-123",
            "--cmd",
            "echo hello",
            "--pty=false",
        ]);
        let Command::Shell(command) = cli.command else {
            panic!("expected top-level shell command");
        };
        assert_eq!(command.reference.as_deref(), Some("sb-123"));
        assert_eq!(command.cmd.as_deref(), Some("echo hello"));
        assert!(!command.pty);
    }

    #[test]
    fn parses_top_level_shell_launch_flags() {
        let cli = Cli::parse_from([
            "modalrs",
            "shell",
            "--from",
            "ubuntu:22.04",
            "--secret",
            "runtime-secret",
            "--volume",
            "shared:/data",
            "--add-local",
            "./README.md:/project/README.md",
            "--region",
            "us-east-1",
        ]);
        let Command::Shell(command) = cli.command else {
            panic!("expected top-level shell command");
        };
        assert_eq!(command.from.as_deref(), Some("ubuntu:22.04"));
        assert_eq!(command.secret_names, vec!["runtime-secret"]);
        assert_eq!(command.volume_mounts, vec!["shared:/data"]);
        assert_eq!(command.local_files, vec!["./README.md:/project/README.md"]);
        assert_eq!(command.regions, vec!["us-east-1"]);
    }

    #[test]
    fn parses_app_rollback_with_version() {
        let cli = Cli::parse_from(["modalrs", "app", "rollback", "my-app", "v3"]);
        let Command::App(command) = cli.command else {
            panic!("expected app command");
        };
        let AppSubcommand::Rollback(command) = command.command else {
            panic!("expected app rollback command");
        };
        assert_eq!(command.app, "my-app");
        assert_eq!(command.version.as_deref(), Some("v3"));
    }

    #[test]
    fn parses_app_dashboard_no_open() {
        let cli = Cli::parse_from(["modalrs", "app", "dashboard", "my-app", "--no-open"]);
        let Command::App(command) = cli.command else {
            panic!("expected app command");
        };
        let AppSubcommand::Dashboard(command) = command.command else {
            panic!("expected app dashboard command");
        };
        assert_eq!(command.app, "my-app");
        assert!(command.no_open);
    }

    #[test]
    fn parses_dict_items_with_repr() {
        let cli = Cli::parse_from(["modalrs", "dict", "items", "cache", "10", "--repr"]);
        let Command::Dict(command) = cli.command else {
            panic!("expected dict command");
        };
        let DictSubcommand::Items(command) = command.command else {
            panic!("expected dict items command");
        };
        assert_eq!(command.name, "cache");
        assert_eq!(command.n, Some(10));
        assert!(command.repr);
    }

    #[test]
    fn parses_container_exec_command() {
        let cli = Cli::parse_from([
            "modalrs",
            "container",
            "exec",
            "ta-123",
            "--pty",
            "--",
            "/bin/bash",
            "-lc",
            "echo hi",
        ]);
        let Command::Container(command) = cli.command else {
            panic!("expected container command");
        };
        let ContainerSubcommand::Exec(command) = command.command else {
            panic!("expected container exec command");
        };
        assert_eq!(command.id, "ta-123");
        assert!(command.pty);
        assert_eq!(
            command.command,
            vec![
                "/bin/bash".to_string(),
                "-lc".to_string(),
                "echo hi".to_string()
            ]
        );
    }

    #[test]
    fn parses_billing_report_args() {
        let cli = Cli::parse_from([
            "modalrs",
            "billing",
            "report",
            "--resolution",
            "d",
            "--tag",
            "team",
            "--tag",
            "project",
        ]);
        let Command::Billing(command) = cli.command else {
            panic!("expected billing command");
        };
        let command = match command.command {
            BillingSubcommand::Report(command) => command,
        };
        assert_eq!(command.resolution.as_deref(), Some("d"));
        assert_eq!(
            command.tags,
            vec!["team".to_string(), "project".to_string()]
        );
    }

    #[test]
    fn parses_hidden_cluster_exec() {
        let cli = Cli::parse_from([
            "modalrs", "cluster", "exec", "cs-123", "--rank", "1", "--", "hostname",
        ]);
        let Command::Cluster(command) = cli.command else {
            panic!("expected cluster command");
        };
        let ClusterSubcommand::Exec(command) = command.command else {
            panic!("expected cluster exec command");
        };
        assert_eq!(command.cluster_id, "cs-123");
        assert_eq!(command.rank, 1);
        assert_eq!(command.command, vec!["hostname".to_string()]);
    }

    #[test]
    fn parses_image_build_command() {
        let cli = Cli::parse_from([
            "modalrs",
            "image",
            "build",
            "--from",
            "python:3.12-slim",
            "--pip-install",
            "rich",
            "--run",
            "python --version",
        ]);
        let Command::Image(command) = cli.command else {
            panic!("expected image command");
        };
        let ImageSubcommand::Build(args) = command.command;
        assert_eq!(args.from.as_deref(), Some("python:3.12-slim"));
        assert_eq!(args.pip_install, vec!["rich"]);
        assert_eq!(args.run, vec!["python --version"]);
    }

    #[test]
    fn parses_image_build_with_optional_add_python_value() {
        let cli = Cli::parse_from(["modalrs", "image", "build", "--add-python"]);
        let Command::Image(command) = cli.command else {
            panic!("expected image command");
        };
        let ImageSubcommand::Build(args) = command.command;
        assert_eq!(args.add_python.as_deref(), Some("3.11"));
    }

    #[test]
    fn parses_agent_codex_up_defaults() {
        let cli = Cli::parse_from(["modalrs", "agent", "codex", "up"]);
        let Command::Agent(command) = cli.command else {
            panic!("expected agent command");
        };
        let super::AgentSubcommand::Codex(command) = command.command;
        let CodexSubcommand::Up(args) = command.command else {
            panic!("expected agent codex up command");
        };
        assert!(args.with_volume.is_none());
        assert!(args.repo.is_none());
        assert_eq!(args.branch, "main");
        assert!(args.pty);
        assert!(args.image_id.is_none());
    }

    #[test]
    fn parses_agent_codex_down_cleanup_volume() {
        let cli = Cli::parse_from([
            "modalrs",
            "agent",
            "codex",
            "down",
            "--sandbox-id",
            "sb-123",
            "--cleanup-volume",
        ]);
        let Command::Agent(command) = cli.command else {
            panic!("expected agent command");
        };
        let super::AgentSubcommand::Codex(command) = command.command;
        let CodexSubcommand::Down(args) = command.command else {
            panic!("expected agent codex down command");
        };
        assert_eq!(args.sandbox_ids, vec!["sb-123"]);
        assert!(args.cleanup_volume);
    }

    #[test]
    fn parses_agent_codex_spawn_requires_sandbox() {
        let err = Cli::try_parse_from(["modalrs", "agent", "codex", "spawn", "fix the tests"])
            .unwrap_err();
        let rendered = err.to_string();
        assert!(rendered.contains("--sandbox-id"));
    }

    #[test]
    fn agent_codex_poll_parses_task_id() {
        let cli = Cli::parse_from(["modalrs", "agent", "codex", "poll", "fc-123"]);
        let Command::Agent(command) = cli.command else {
            panic!("expected agent command");
        };
        let super::AgentSubcommand::Codex(command) = command.command;
        let CodexSubcommand::Poll(args) = command.command else {
            panic!("expected agent codex poll command");
        };
        assert_eq!(args.task_id, "fc-123");
    }

    #[test]
    fn parses_sandbox_ssh_command() {
        let cli = Cli::parse_from([
            "modalrs",
            "sandbox",
            "ssh",
            "sb-123",
            "--pubkey",
            "~/.ssh/id_ed25519.pub",
        ]);
        let Command::Sandbox(command) = cli.command else {
            panic!("expected sandbox command");
        };
        let SandboxSubcommand::Ssh(command) = command.command else {
            panic!("expected sandbox ssh command");
        };
        assert_eq!(command.id, "sb-123");
        assert_eq!(command.pubkey_sources, vec!["~/.ssh/id_ed25519.pub"]);
        assert!(command.env_keys.is_empty());
        assert!(command.identity_file.is_none());
        assert!(!command.add_ssh_config);
    }

    #[test]
    fn parses_sandbox_ssh_command_with_add_ssh_config_flag() {
        let cli = Cli::parse_from(["modalrs", "sandbox", "ssh", "sb-123", "--add-ssh-config"]);
        let Command::Sandbox(command) = cli.command else {
            panic!("expected sandbox command");
        };
        let SandboxSubcommand::Ssh(command) = command.command else {
            panic!("expected sandbox ssh command");
        };
        assert_eq!(command.id, "sb-123");
        assert!(command.add_ssh_config);
    }

    #[test]
    fn parses_sandbox_tunnels_with_no_add_ssh_config() {
        let cli = Cli::parse_from([
            "modalrs",
            "sandbox",
            "tunnels",
            "sb-123",
            "--env-key",
            "GITHUB_TOKEN",
            "--identity-file",
            "~/.ssh/custom",
            "--no-add-ssh-config",
        ]);
        let Command::Sandbox(command) = cli.command else {
            panic!("expected sandbox command");
        };
        let SandboxSubcommand::Tunnels(command) = command.command else {
            panic!("expected sandbox tunnels command");
        };
        assert_eq!(command.id, "sb-123");
        assert_eq!(command.env_keys, vec!["GITHUB_TOKEN"]);
        assert_eq!(command.identity_file.as_deref(), Some("~/.ssh/custom"));
        assert!(command.no_add_ssh_config);
    }

    #[test]
    fn parses_sandbox_terminate_all() {
        let cli = Cli::parse_from(["modalrs", "sandbox", "terminate", "--all"]);
        let Command::Sandbox(command) = cli.command else {
            panic!("expected sandbox command");
        };
        let SandboxSubcommand::Terminate(SandboxTerminateArgs { id, all }) = command.command else {
            panic!("expected sandbox terminate command");
        };
        assert!(id.is_none());
        assert!(all);
    }

    #[test]
    fn rejects_top_level_ssh_command() {
        let err = Cli::try_parse_from(["modalrs", "ssh", "sb-123"]).unwrap_err();
        let rendered = err.to_string();
        assert!(rendered.contains("unrecognized subcommand 'ssh'"));
    }

    #[test]
    fn parses_volume_create_with_allow_existing() {
        let cli = Cli::parse_from(["modalrs", "volume", "create", "dataset", "--allow-existing"]);
        let Command::Volume(command) = cli.command else {
            panic!("expected volume command");
        };
        assert!(matches!(command.command, VolumeSubcommand::Create(_)));
    }

    #[test]
    fn parses_nfs_put() {
        let cli = Cli::parse_from(["modalrs", "nfs", "put", "shared", "./local", "/remote"]);
        let Command::Nfs(command) = cli.command else {
            panic!("expected nfs command");
        };
        assert!(matches!(command.command, NfsSubcommand::Put(_)));
    }

    #[test]
    fn parses_sandbox_fs_get_with_zip_and_force() {
        let cli = Cli::parse_from([
            "modalrs",
            "sandbox",
            "fs",
            "get",
            "sb-123",
            "/tmp/data",
            "backup.zip",
            "--zip",
            "--force",
        ]);
        let Command::Sandbox(command) = cli.command else {
            panic!("expected sandbox command");
        };
        let SandboxSubcommand::Fs(fs_command) = command.command else {
            panic!("expected sandbox fs command");
        };
        assert!(matches!(fs_command.command, SandboxFsSubcommand::Get(_)));
    }
}
