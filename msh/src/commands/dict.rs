use anyhow::Result;
use base64::{Engine as _, engine::general_purpose};
use clap::{Args, Subcommand};
use futures_util::StreamExt;
use modal_rs::{DictCreateOptions, DictDeleteOptions, DictListOptions, ModalClient};

use crate::commands::{env_name, helpers::confirm_or_bail};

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

    println!("Created dict '{}' with ID: {}", name, dict.id());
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
        if dicts.is_empty() {
            println!("No dicts found.");
            return Ok(());
        }
        for dict in &dicts {
            let name = dict.name.as_deref().unwrap_or(&dict.id);
            println!("{}", name);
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
    println!("Cleared dict '{}'", name);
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
    println!("Deleted dict '{}'", name);
    Ok(())
}

async fn get(env: Option<String>, name: &str, key: &str) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let mut dict = client
        .dicts()
        .create(name, &environment, DictCreateOptions::default())
        .await?;

    match dict.get(key).await? {
        Some(value) => {
            // Try to print as UTF-8 string, otherwise print repr
            if let Ok(s) = std::str::from_utf8(&value) {
                println!("{}", s);
            } else {
                println!("{:?}", value);
            }
        }
        None => {
            eprintln!("Key '{}' not found in dict '{}'", key, name);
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
        .create(name, &environment, DictCreateOptions::create_if_missing())
        .await?;

    dict.put(key, value.as_bytes().to_vec()).await?;
    println!("Set key '{}' in dict '{}'", key, name);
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
        .create(name, &environment, DictCreateOptions::default())
        .await?;

    let mut stream = dict.contents().await?;
    let mut count = 0;
    let mut items = Vec::new();

    while let Some(result) = stream.next().await {
        let (key_bytes, value) = result?;

        if json {
            let key_utf8 = std::str::from_utf8(&key_bytes).ok();
            let value_utf8 = std::str::from_utf8(&value).ok();
            items.push(serde_json::json!({
                "key": key_utf8,
                "value": value_utf8,
                "key_base64": general_purpose::STANDARD.encode(&key_bytes),
                "value_base64": general_purpose::STANDARD.encode(&value),
            }));
        } else {
            let key = std::str::from_utf8(&key_bytes).unwrap_or("<binary>");
            if repr {
                println!("{}: {:?}", key, value);
            } else {
                let val_str = std::str::from_utf8(&value).unwrap_or("<binary>");
                println!("{}: {}", key, val_str);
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
