use std::path::PathBuf;

use clap::{Parser, ValueEnum};
use serde::Deserialize;

#[derive(Parser, Debug)]
#[command(name = "asi", about = "Provision Modal sandboxes for AI agents")]
pub struct Cli {
    /// Number of Codex sandboxes to create.
    #[arg(long)]
    pub codex: Option<usize>,

    /// Number of Claude Code sandboxes to create.
    #[arg(long)]
    pub claude: Option<usize>,

    /// Source strategy for code delivery.
    #[arg(long, value_enum)]
    pub source: Option<SourceStrategy>,

    /// Exclude local uncommitted/unpushed changes (only meaningful with git-clone).
    #[arg(long)]
    pub no_local_changes: bool,

    /// Override image ID.
    #[arg(long)]
    pub image: Option<String>,

    /// Path to config file.
    #[arg(long, default_value = ".agents/asi/config.toml")]
    pub config: PathBuf,
}

#[derive(Debug, Clone, Copy, Deserialize, ValueEnum, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SourceStrategy {
    /// Clone from git remote, apply local patches.
    GitClone,
    /// Walk CWD and upload files via sandbox filesystem.
    UploadCwd,
    /// Don't sync any code into the sandbox.
    None,
}
