use std::collections::HashMap;

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use modal_rs::{ModalClient, SecretDeleteOptions, SecretFromMapOptions, SecretListOptions};

use crate::commands::{env_name, helpers::confirm_or_bail, output::OutputStyle};

#[derive(Args)]
pub struct SecretArgs {
    #[command(subcommand)]
    pub command: SecretCommands,
}

#[derive(Subcommand)]
pub enum SecretCommands {
    /// List secrets
    List {
        #[arg(long, help = "Output as JSON")]
        json: bool,
    },
    /// Create a secret
    Create {
        #[arg(help = "Secret name")]
        name: String,
        #[arg(help = "Key=value pairs")]
        values: Vec<String>,
        #[arg(long, help = "Load from .env file")]
        from_dotenv: Option<String>,
        #[arg(long, help = "Load from JSON file")]
        from_json: Option<String>,
        #[arg(long, help = "Overwrite if exists")]
        force: bool,
    },
    /// Update (or create) a secret
    #[command(alias = "upsert")]
    Update {
        #[arg(help = "Secret name")]
        name: String,
        #[arg(help = "Key=value pairs")]
        values: Vec<String>,
        #[arg(long, help = "Load from .env file")]
        from_dotenv: Option<String>,
        #[arg(long, help = "Load from JSON file")]
        from_json: Option<String>,
    },
    /// Delete a secret
    Delete {
        #[arg(help = "Secret name")]
        name: String,
        #[arg(long, help = "Don't error if not found")]
        allow_missing: bool,
        #[arg(short, long, help = "Skip confirmation")]
        yes: bool,
    },
}

pub async fn run(args: SecretArgs, env: Option<String>) -> Result<()> {
    match args.command {
        SecretCommands::List { json } => list(env, json).await,
        SecretCommands::Create {
            name,
            values,
            from_dotenv,
            from_json,
            force,
        } => create(env, &name, values, from_dotenv, from_json, force).await,
        SecretCommands::Update {
            name,
            values,
            from_dotenv,
            from_json,
        } => update(env, &name, values, from_dotenv, from_json).await,
        SecretCommands::Delete {
            name,
            allow_missing,
            yes,
        } => delete(env, &name, allow_missing, yes).await,
    }
}

async fn list(env: Option<String>, json: bool) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;
    let secrets = client
        .secrets()
        .list(&environment, SecretListOptions::default())
        .await?;

    if json {
        let items: Vec<serde_json::Value> = secrets
            .iter()
            .map(|s| {
                serde_json::json!({
                    "id": s.id,
                    "name": s.name,
                    "created_at": s.created_at,
                    "created_by": s.created_by,
                    "last_used_at": s.last_used_at,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&items)?);
    } else {
        let style = OutputStyle::stdout();
        if secrets.is_empty() {
            println!("{}", style.subtle("No secrets found."));
            return Ok(());
        }
        if style.is_tty() {
            println!("{}", style.header_with_count("Secrets", secrets.len()));
            println!("{}", style.separator());
        }
        for secret in &secrets {
            let name = secret.name.as_deref().unwrap_or(&secret.id);
            println!("{}", style.bullet(style.accent(name)));
        }
    }

    Ok(())
}

async fn create(
    env: Option<String>,
    name: &str,
    values: Vec<String>,
    from_dotenv: Option<String>,
    from_json: Option<String>,
    _force: bool,
) -> Result<()> {
    let env_map = parse_secret_values(values, from_dotenv, from_json)?;

    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let secret = client
        .secrets()
        .from_map(env_map, &environment, SecretFromMapOptions::default())
        .await?;

    let style = OutputStyle::stdout();
    println!(
        "{}",
        style.success(&format!(
            "Created secret '{}' with ID: {}",
            name,
            secret.id()
        ))
    );
    Ok(())
}

async fn update(
    env: Option<String>,
    name: &str,
    values: Vec<String>,
    from_dotenv: Option<String>,
    from_json: Option<String>,
) -> Result<()> {
    let env_map = parse_secret_values(values, from_dotenv, from_json)?;

    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let secret = client.secrets().upsert(name, env_map, &environment).await?;

    let style = OutputStyle::stdout();
    println!(
        "{}",
        style.success(&format!("Updated secret '{}' (id: {})", name, secret.id()))
    );
    Ok(())
}

fn parse_secret_values(
    values: Vec<String>,
    from_dotenv: Option<String>,
    from_json: Option<String>,
) -> Result<HashMap<String, String>> {
    let mut env_map: HashMap<String, String> = HashMap::new();

    if let Some(dotenv_path) = from_dotenv {
        let content = std::fs::read_to_string(&dotenv_path)
            .with_context(|| format!("Failed to read dotenv file: {}", dotenv_path))?;
        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((key, value)) = line.split_once('=') {
                let value = value.trim_matches('"').trim_matches('\'');
                env_map.insert(key.trim().to_string(), value.to_string());
            }
        }
    }

    if let Some(json_path) = from_json {
        let content = std::fs::read_to_string(&json_path)
            .with_context(|| format!("Failed to read JSON file: {}", json_path))?;
        let json_map: HashMap<String, String> = serde_json::from_str(&content)
            .with_context(|| format!("Failed to parse JSON file: {}", json_path))?;
        env_map.extend(json_map);
    }

    for value in values {
        if let Some((key, val)) = value.split_once('=') {
            env_map.insert(key.to_string(), val.to_string());
        } else {
            bail!("Invalid key=value pair: {}", value);
        }
    }

    if env_map.is_empty() {
        bail!("No secret values provided. Use KEY=VALUE arguments, --from-dotenv, or --from-json.");
    }

    Ok(env_map)
}

async fn delete(env: Option<String>, name: &str, allow_missing: bool, yes: bool) -> Result<()> {
    confirm_or_bail(
        yes,
        &format!("Warning: This will permanently delete secret '{}'.", name),
    )?;

    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let options = if allow_missing {
        SecretDeleteOptions::allow_missing()
    } else {
        SecretDeleteOptions::default()
    };

    client.secrets().delete(name, &environment, options).await?;
    let style = OutputStyle::stdout();
    println!("{}", style.success(&format!("Deleted secret '{}'", name)));
    Ok(())
}
