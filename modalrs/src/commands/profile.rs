use anyhow::Result;
use clap::{Args, Subcommand};
use modal_rs::config;

use crate::commands::output::OutputStyle;

#[derive(Args)]
pub struct ProfileArgs {
    #[command(subcommand)]
    pub command: ProfileCommands,
}

#[derive(Subcommand)]
pub enum ProfileCommands {
    /// Activate a profile
    Activate {
        #[arg(help = "Profile name")]
        profile: String,
    },
    /// Show current profile
    Current,
    /// List profiles
    List {
        #[arg(long, help = "Output as JSON")]
        json: bool,
    },
}

pub async fn run(args: ProfileArgs) -> Result<()> {
    match args.command {
        ProfileCommands::Activate { profile } => activate(&profile),
        ProfileCommands::Current => current(),
        ProfileCommands::List { json } => list(json),
    }
}

fn activate(profile: &str) -> Result<()> {
    config::activate_profile(profile)?;
    let style = OutputStyle::stdout();
    let message = format!("Activated profile '{}'", profile);
    if style.is_tty() {
        println!("{}", style.success(&message));
    } else {
        println!("{}", message);
    }
    Ok(())
}

fn current() -> Result<()> {
    let name = config::get_active_profile_name()?;
    let style = OutputStyle::stdout();
    if style.is_tty() {
        println!("{}", style.accent(&name));
    } else {
        println!("{}", name);
    }
    Ok(())
}

fn list(json: bool) -> Result<()> {
    let profiles = config::list_profiles()?;
    let active = config::get_active_profile_name().ok();

    if json {
        let items: Vec<serde_json::Value> = profiles
            .iter()
            .map(|(name, profile)| {
                serde_json::json!({
                    "name": name,
                    "active": active.as_ref() == Some(name),
                    "environment": profile.environment,
                    "server_url": profile.server_url,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&items)?);
    } else {
        let style = OutputStyle::stdout();
        if profiles.is_empty() {
            println!("{}", style.subtle("No profiles found."));
            return Ok(());
        }
        if !style.is_tty() {
            for (name, profile) in &profiles {
                let marker = if active.as_ref() == Some(name) {
                    " *"
                } else {
                    ""
                };
                let env_info = profile
                    .environment
                    .as_ref()
                    .map(|e| format!(" (env: {})", e))
                    .unwrap_or_default();
                println!("{}{}{}", name, marker, env_info);
            }
            return Ok(());
        }

        println!("{}", style.header_with_count("Profiles", profiles.len()));
        println!("{}", style.separator());
        for (name, profile) in &profiles {
            let is_active = active.as_ref() == Some(name);
            let marker = if is_active {
                style.success("*")
            } else {
                style.subtle("-")
            };
            let name_display = if is_active {
                style.success(name)
            } else {
                style.accent(name)
            };
            let env_info = profile
                .environment
                .as_ref()
                .map(|e| format!(" (env: {})", e))
                .unwrap_or_default();
            let env_info = if env_info.is_empty() {
                env_info
            } else {
                style.subtle(&env_info)
            };
            println!("{} {}{}", marker, name_display, env_info);
        }
    }

    Ok(())
}
