use anyhow::Result;
use clap::{Args, Subcommand};

use super::not_implemented;

#[derive(Args)]
pub struct QueueArgs {
    #[command(subcommand)]
    pub command: QueueCommands,
}

#[derive(Subcommand)]
pub enum QueueCommands {
    /// Create a queue
    Create {
        #[arg(help = "Queue name")]
        name: String,
    },
    /// Delete a queue
    Delete {
        #[arg(help = "Queue name")]
        name: String,
        #[arg(long, help = "Don't error if not found")]
        allow_missing: bool,
        #[arg(short, long, help = "Skip confirmation")]
        yes: bool,
    },
    /// List queues
    List {
        #[arg(long, help = "Output as JSON")]
        json: bool,
    },
    /// Clear items from a queue
    Clear {
        #[arg(help = "Queue name")]
        name: String,
        #[arg(short, long, help = "Partition key")]
        partition: Option<String>,
        #[arg(short, long, help = "Clear all partitions")]
        all: bool,
        #[arg(short, long, help = "Skip confirmation")]
        yes: bool,
    },
    /// Peek at items in a queue
    Peek {
        #[arg(help = "Queue name")]
        name: String,
        #[arg(help = "Number of items to peek", default_value = "1")]
        n: usize,
        #[arg(short, long, help = "Partition key")]
        partition: Option<String>,
    },
    /// Get queue length
    Len {
        #[arg(help = "Queue name")]
        name: String,
        #[arg(short, long, help = "Partition key")]
        partition: Option<String>,
        #[arg(short, long, help = "Total across all partitions")]
        total: bool,
    },
}

pub async fn run(args: QueueArgs, _env: Option<String>) -> Result<()> {
    match args.command {
        QueueCommands::Create { .. } => not_implemented("queue create"),
        QueueCommands::Delete { .. } => not_implemented("queue delete"),
        QueueCommands::List { .. } => not_implemented("queue list"),
        QueueCommands::Clear { .. } => not_implemented("queue clear"),
        QueueCommands::Peek { .. } => not_implemented("queue peek"),
        QueueCommands::Len { .. } => not_implemented("queue len"),
    }
}
