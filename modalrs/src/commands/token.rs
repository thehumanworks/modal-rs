use anyhow::Result;
use clap::{Args, Subcommand};

use super::not_implemented;

#[derive(Args)]
pub struct TokenArgs {
    #[command(subcommand)]
    pub command: TokenCommands,
}

#[derive(Subcommand)]
pub enum TokenCommands {
    /// Set token credentials
    Set {
        #[arg(long, help = "Token ID")]
        token_id: Option<String>,
        #[arg(long, help = "Token secret")]
        token_secret: Option<String>,
        #[arg(long, help = "Profile name")]
        profile: Option<String>,
        #[arg(long, default_value = "true", help = "Activate profile")]
        activate: bool,
        #[arg(long, default_value = "true", help = "Verify token")]
        verify: bool,
    },
    /// Create a new token
    New {
        #[arg(long, help = "Profile name")]
        profile: Option<String>,
        #[arg(long, default_value = "true", help = "Activate profile")]
        activate: bool,
        #[arg(long, default_value = "true", help = "Verify token")]
        verify: bool,
        #[arg(long, help = "Source")]
        source: Option<String>,
    },
    /// Show token info
    Info,
}

pub async fn run(args: TokenArgs) -> Result<()> {
    match args.command {
        TokenCommands::Set { .. } => not_implemented("token set"),
        TokenCommands::New { .. } => not_implemented("token new"),
        TokenCommands::Info => not_implemented("token info"),
    }
}
