use anyhow::Result;
use clap::{Args, Subcommand};

use super::not_implemented;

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

pub async fn run(args: DictArgs, _env: Option<String>) -> Result<()> {
    match args.command {
        DictCommands::Create { .. } => not_implemented("dict create"),
        DictCommands::List { .. } => not_implemented("dict list"),
        DictCommands::Clear { .. } => not_implemented("dict clear"),
        DictCommands::Delete { .. } => not_implemented("dict delete"),
        DictCommands::Get { .. } => not_implemented("dict get"),
        DictCommands::Items { .. } => not_implemented("dict items"),
    }
}
