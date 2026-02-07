mod cli;
#[cfg(test)]
mod cli_tests;
mod commands;
mod io;
mod tui;
mod web;

use anyhow::Result;
use clap::Parser;
use cli::{Cli, Commands};

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let _output_guard = if cli.verbose {
        Some(modal_rs::enable_output())
    } else {
        None
    };
    dispatch(cli).await
}

pub async fn dispatch(cli: Cli) -> Result<()> {
    match cli.command {
        Commands::App(args) => commands::app::run(args).await,
        Commands::Config(args) => commands::config::run(args).await,
        Commands::Container(args) => commands::container::run(args).await,
        Commands::Deploy(args) => commands::deploy::run(args, cli.env).await,
        Commands::Dict(args) => commands::dict::run(args, cli.env).await,
        Commands::Environment(args) => commands::environment::run(args).await,
        Commands::Image(args) => commands::image::run(args, cli.env).await,
        Commands::Launch(args) => commands::launch::run(args, cli.env).await,
        Commands::Poll(args) => commands::poll::run(args, cli.env).await,
        Commands::Profile(args) => commands::profile::run(args).await,
        Commands::Queue(args) => commands::queue::run(args, cli.env).await,
        Commands::Run(args) => commands::run::run(args, cli.env).await,
        Commands::Secret(args) => commands::secret::run(args, cli.env).await,
        Commands::Serve(args) => commands::serve::run(args, cli.env).await,
        Commands::Setup(args) => commands::setup::run(args).await,
        Commands::Shell(args) => commands::shell::run(args, cli.env).await,
        Commands::Spawn(args) => commands::spawn::run(args, cli.env).await,
        Commands::Token(args) => commands::token::run(args).await,
        Commands::Alias(args) => commands::alias::run(args, cli.env).await,
        Commands::Tui => {
            let env = cli.env.clone();
            loop {
                match tui::run(env.clone())? {
                    tui::TuiExit::Quit => break Ok(()),
                    tui::TuiExit::Shell { sandbox_id } => {
                        let args = commands::shell::ShellArgs {
                            reference: Some(sandbox_id),
                            cmd: "/bin/bash".to_string(),
                            image: None,
                            add_python: None,
                            volume: Vec::new(),
                            add_local: Vec::new(),
                            secret: Vec::new(),
                            cpu: None,
                            memory: None,
                            gpu: None,
                            cloud: None,
                            region: None,
                            pty: true,
                            module: false,
                        };
                        commands::shell::run(args, env.clone()).await?;
                    }
                }
            }
        }
        Commands::Volume(args) => commands::volume::run(args, cli.env).await,
        Commands::Sandbox(args) => commands::sandbox::run(args, cli.env).await,
        Commands::Web(args) => commands::web::run(args).await,
    }
}
