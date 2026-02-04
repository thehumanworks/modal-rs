use anyhow::Result;
use base64::{Engine as _, engine::general_purpose};
use clap::{Args, Subcommand};
use futures_util::StreamExt;
use modal_rs::{DictCreateOptions, DictDeleteOptions, DictListOptions, ModalClient};

use crate::commands::{env_name, helpers::confirm_or_bail, output::OutputStyle};

use modal_rs::pickle;

#[derive(Args)]
pub struct DictArgs {
    #[command(subcommand)]
    pub command: DictCommands,
}

#[derive(Subcommand)]
pub enum DictCommands {
    /// Create a dict
    Create {
        #[arg(help = "Dict name")]
        name: String,
    },
    /// List dicts
    List {
        #[arg(long, help = "Output as JSON")]
        json: bool,
    },
    /// Clear all items from a dict
    Clear {
        #[arg(help = "Dict name")]
        name: String,
        #[arg(short, long, help = "Skip confirmation")]
        yes: bool,
    },
    /// Delete a dict
    Delete {
        #[arg(help = "Dict name")]
        name: String,
        #[arg(long, help = "Don't error if not found")]
        allow_missing: bool,
        #[arg(short, long, help = "Skip confirmation")]
        yes: bool,
    },
    /// Get a value from a dict
    Get {
        #[arg(help = "Dict name")]
        name: String,
        #[arg(help = "Key")]
        key: String,
    },
    /// Set a value in a dict
    Put {
        #[arg(help = "Dict name")]
        name: String,
        #[arg(help = "Key")]
        key: String,
        #[arg(help = "Value")]
        value: String,
    },
    /// List items in a dict
    Items {
        #[arg(help = "Dict name")]
        name: String,
        #[arg(help = "Number of items to show", default_value = "20")]
        n: usize,
        #[arg(short, long, help = "Show all items")]
        all: bool,
        #[arg(short, long, help = "Show repr format")]
        repr: bool,
        #[arg(long, help = "Output as JSON")]
        json: bool,
    },
}

pub async fn run(args: DictArgs, env: Option<String>) -> Result<()> {
    match args.command {
        DictCommands::Create { name } => create(env, &name).await,
        DictCommands::List { json } => list(env, json).await,
        DictCommands::Clear { name, yes } => clear(env, &name, yes).await,
        DictCommands::Delete {
            name,
            allow_missing,
            yes,
        } => delete(env, &name, allow_missing, yes).await,
        DictCommands::Get { name, key } => get(env, &name, &key).await,
        DictCommands::Put { name, key, value } => put(env, &name, &key, &value).await,
        DictCommands::Items {
            name,
            n,
            all,
            repr,
            json,
        } => items(env, &name, n, all, repr, json).await,
    }
}

async fn create(env: Option<String>, name: &str) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let dict = client
        .dicts()
        .create(name, &environment, DictCreateOptions::create_if_missing())
        .await?;

    let style = OutputStyle::stdout();
    println!(
        "{}",
        style.success(&format!("Created dict '{}' with ID: {}", name, dict.id()))
    );
    Ok(())
}

async fn list(env: Option<String>, json: bool) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let dicts = client
        .dicts()
        .list(&environment, DictListOptions::default())
        .await?;

    if json {
        let items: Vec<serde_json::Value> = dicts
            .iter()
            .map(|d| {
                serde_json::json!({
                    "id": d.id,
                    "name": d.name,
                    "created_at": d.created_at,
                    "created_by": d.created_by,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&items)?);
    } else {
        let style = OutputStyle::stdout();
        if dicts.is_empty() {
            println!("{}", style.subtle("No dicts found."));
            return Ok(());
        }
        if style.is_tty() {
            println!("{}", style.header_with_count("Dicts", dicts.len()));
            println!("{}", style.separator());
        }
        for dict in &dicts {
            let name = dict.name.as_deref().unwrap_or(&dict.id);
            println!("{}", style.bullet(style.accent(name)));
        }
    }
    Ok(())
}

async fn clear(env: Option<String>, name: &str, yes: bool) -> Result<()> {
    confirm_or_bail(
        yes,
        &format!("Warning: This will clear all items from dict '{}'.", name),
    )?;

    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let mut dict = client
        .dicts()
        .create(name, &environment, DictCreateOptions::default())
        .await?;

    dict.clear().await?;
    let style = OutputStyle::stdout();
    println!("{}", style.success(&format!("Cleared dict '{}'", name)));
    Ok(())
}

async fn delete(env: Option<String>, name: &str, allow_missing: bool, yes: bool) -> Result<()> {
    confirm_or_bail(
        yes,
        &format!("Warning: This will permanently delete dict '{}'.", name),
    )?;

    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let options = if allow_missing {
        DictDeleteOptions::allow_missing()
    } else {
        DictDeleteOptions::default()
    };

    client.dicts().delete(name, &environment, options).await?;
    let style = OutputStyle::stdout();
    println!("{}", style.success(&format!("Deleted dict '{}'", name)));
    Ok(())
}

async fn get(env: Option<String>, name: &str, key: &str) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let mut dict = client
        .dicts()
        .from_name(name, &environment, DictCreateOptions::default())
        .await?;

    match dict.get::<String>(key).await? {
        Some(value) => {
            println!("{}", value);
        }
        None => {
            let style = OutputStyle::stderr();
            eprintln!(
                "{}",
                style.error(&format!("Key '{}' not found in dict '{}'", key, name))
            );
            std::process::exit(1);
        }
    }
    Ok(())
}

async fn put(env: Option<String>, name: &str, key: &str, value: &str) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let mut dict = client
        .dicts()
        .from_name(name, &environment, DictCreateOptions::create_if_missing())
        .await?;

    dict.put(key, &value.to_string()).await?;
    let style = OutputStyle::stdout();
    println!(
        "{}",
        style.success(&format!("Set key '{}' in dict '{}'", key, name))
    );
    Ok(())
}

async fn items(
    env: Option<String>,
    name: &str,
    n: usize,
    all: bool,
    repr: bool,
    json: bool,
) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let mut dict = client
        .dicts()
        .from_name(name, &environment, DictCreateOptions::default())
        .await?;

    let mut stream = dict.contents().await?;
    let mut count = 0;
    let mut items = Vec::new();

    while let Some(result) = stream.next().await {
        let (key_bytes, value) = result?;

        // Try to decode pickled keys/values as strings
        let key_decoded: Option<String> = pickle::decode(&key_bytes).ok();
        let value_decoded: Option<String> = pickle::decode(&value).ok();

        if json {
            items.push(serde_json::json!({
                "key": key_decoded,
                "value": value_decoded,
                "key_base64": general_purpose::STANDARD.encode(&key_bytes),
                "value_base64": general_purpose::STANDARD.encode(&value),
            }));
        } else {
            let style = OutputStyle::stdout();
            let key_display = key_decoded.as_deref().unwrap_or("<binary>");
            let key_display = style.accent(key_display);
            if repr {
                println!("{}: {:?}", key_display, value);
            } else {
                let val_display = value_decoded.as_deref().unwrap_or("<binary>");
                println!("{}: {}", key_display, val_display);
            }
        }

        count += 1;
        if !all && count >= n {
            break;
        }
    }

    if json {
        println!("{}", serde_json::to_string_pretty(&items)?);
    }

    Ok(())
}
