use anyhow::Result;
use clap::Args;

use super::not_implemented;

#[derive(Args)]
pub struct SetupArgs {
    #[arg(long, help = "Profile name")]
    pub profile: Option<String>,
}

pub async fn run(_args: SetupArgs) -> Result<()> {
    not_implemented("setup")
}
