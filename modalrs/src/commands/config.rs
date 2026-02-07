use anyhow::Result;
use clap::{Args, Subcommand};
use modal_rs::config;

use crate::commands::output::OutputStyle;

#[derive(Args)]
pub struct ConfigArgs {
    #[command(subcommand)]
    pub command: ConfigCommands,
}

#[derive(Subcommand)]
pub enum ConfigCommands {
    /// Show current configuration
    Show {
        #[arg(long, help = "Don't redact secrets")]
        no_redact: bool,
    },
    /// Set default environment
    SetEnvironment {
        #[arg(help = "Environment name")]
        name: String,
    },
}

pub async fn run(args: ConfigArgs) -> Result<()> {
    match args.command {
        ConfigCommands::Show { no_redact } => show_config(!no_redact),
        ConfigCommands::SetEnvironment { name } => set_environment(&name),
    }
}

fn show_config(redact: bool) -> Result<()> {
    let config = config::read_modal_config()?;
    let path = config::get_config_path()?;

    let style = OutputStyle::stdout();
    if style.is_tty() {
        println!("{}", style.header("Modal config"));
        println!("{}", style.separator());
        println!("{}", style.kv("Config file", path.display()));
        println!("{}", style.kv("Profile", config.profile));
        println!("{}", style.kv("Server URL", config.server_url));

        if redact {
            let token_preview: String = config.token_id.chars().take(8).collect();
            println!("{}", style.kv("Token ID", format!("{token_preview}...")));
            println!("{}", style.kv("Token Secret", "[REDACTED]"));
        } else {
            println!("{}", style.kv("Token ID", config.token_id));
            println!("{}", style.kv("Token Secret", config.token_secret));
        }

        if let Some(env) = &config.environment {
            println!("{}", style.kv("Environment", env));
        }
        if let Some(version) = &config.image_builder_version {
            println!("{}", style.kv("Image Builder Version", version));
        }
        if let Some(level) = &config.loglevel {
            println!("{}", style.kv("Log Level", level));
        }
        if config.task_command_router_insecure {
            println!("{}", style.kv("Task Command Router Insecure", "true"));
        }
    } else {
        println!("Config file: {}", path.display());
        println!("Profile: {}", config.profile);
        println!("Server URL: {}", config.server_url);

        if redact {
            println!(
                "Token ID: {}...",
                &config.token_id.chars().take(8).collect::<String>()
            );
            println!("Token Secret: [REDACTED]");
        } else {
            println!("Token ID: {}", config.token_id);
            println!("Token Secret: {}", config.token_secret);
        }

        if let Some(env) = &config.environment {
            println!("Environment: {}", env);
        }
        if let Some(version) = &config.image_builder_version {
            println!("Image Builder Version: {}", version);
        }
        if let Some(level) = &config.loglevel {
            println!("Log Level: {}", level);
        }
        if config.task_command_router_insecure {
            println!("Task Command Router Insecure: true");
        }
    }

    Ok(())
}

fn set_environment(name: &str) -> Result<()> {
    config::set_default_environment(name)?;
    let style = OutputStyle::stdout();
    let message = format!("Default environment set to '{}'", name);
    if style.is_tty() {
        println!("{}", style.success(&message));
    } else {
        println!("{}", message);
    }
    Ok(())
}
