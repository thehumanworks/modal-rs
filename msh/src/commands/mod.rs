pub mod app;
pub mod config;
pub mod container;
pub mod deploy;
pub mod dict;
pub mod environment;
pub mod launch;
pub mod profile;
pub mod queue;
pub mod run;
pub mod sandbox;
pub mod secret;
pub mod serve;
pub mod setup;
pub mod shell;
pub mod token;
pub mod volume;

use anyhow::{bail, Result};
use modal_rs::ModalClient;

pub fn not_implemented(command: &str) -> Result<()> {
    bail!("{command}: not yet implemented")
}

pub fn env_name(client: &ModalClient, cli_env: Option<String>) -> Result<String> {
    if let Some(env) = cli_env {
        return Ok(env);
    }

    if let Some(env) = client.environment() {
        return Ok(env.to_string());
    }

    if let Ok(env) = std::env::var("MODAL_ENVIRONMENT")
        && !env.trim().is_empty()
    {
        return Ok(env);
    }

    bail!("No environment specified. Use --env or set MODAL_ENVIRONMENT.")
}
