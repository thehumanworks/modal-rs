use clap::{Parser, Subcommand};

use crate::commands::{
    alias::AliasArgs, app::AppArgs, config::ConfigArgs, container::ContainerArgs,
    deploy::DeployArgs, dict::DictArgs, environment::EnvironmentArgs, image::ImageArgs,
    launch::LaunchArgs, poll::PollArgs, profile::ProfileArgs, queue::QueueArgs, run::RunArgs,
    sandbox::SandboxArgs, secret::SecretArgs, serve::ServeArgs, setup::SetupArgs,
    shell::ShellArgs, spawn::SpawnArgs, token::TokenArgs, volume::VolumeArgs, web::WebArgs,
};

#[derive(Parser)]
#[command(name = "modal")]
#[command(author, version, about = "Modal client for Rust", long_about = None)]
#[command(propagate_version = true)]
pub struct Cli {
    #[arg(short, long, global = true, help = "Environment to use")]
    pub env: Option<String>,

    #[arg(long, global = true, help = "Enable verbose log output")]
    pub verbose: bool,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
    // === Core Runtime ===
    /// Deploy an application
    Deploy(DeployArgs),

    /// Serve an application (hot-reload dev mode)
    Serve(ServeArgs),

    /// Run a function or local entrypoint
    Run(RunArgs),

    /// Spawn a function call asynchronously
    Spawn(SpawnArgs),

    /// Open a shell in a container or sandbox
    Shell(ShellArgs),

    /// Launch a dev environment (Jupyter, VS Code)
    Launch(LaunchArgs),

    /// Poll a spawned function call for its result
    Poll(PollArgs),

    // === Onboarding ===
    /// Set up Modal credentials
    Setup(SetupArgs),

    // === Deployments ===
    /// Manage deployed applications
    App(AppArgs),

    /// Manage running containers
    Container(ContainerArgs),

    // === Storage ===
    /// Manage dicts (key-value stores)
    Dict(DictArgs),

    /// Manage queues
    Queue(QueueArgs),

    /// Manage secrets
    Secret(SecretArgs),

    /// Manage volumes
    Volume(VolumeArgs),

    /// Manage images
    Image(ImageArgs),

    // === Configuration ===
    /// Manage configuration
    Config(ConfigArgs),

    /// Manage environments
    Environment(EnvironmentArgs),

    /// Manage profiles
    Profile(ProfileArgs),

    /// Manage tokens
    Token(TokenArgs),

    // === modalrs Extensions ===
    /// Manage command aliases (modalrs extension)
    Alias(AliasArgs),

    /// Manage sandboxes (modalrs extension)
    Sandbox(SandboxArgs),

    /// Open interactive TUI (modalrs extension)
    Tui,

    /// Start web UI server (modalrs extension)
    Web(WebArgs),
}
