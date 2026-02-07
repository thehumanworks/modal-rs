pub mod alias;
pub mod app;
pub mod config;
pub mod container;
pub mod deploy;
pub mod dict;
pub mod environment;
pub mod helpers;
pub mod image;
pub mod launch;
pub mod output;
pub mod poll;
pub mod profile;
pub mod queue;
pub mod run;
pub mod sandbox;
pub mod secret;
pub mod serve;
pub mod setup;
pub mod spawn;
pub mod shell;
pub mod token;
pub mod volume;
pub mod web;

use anyhow::{Result, bail};
use modal_rs::ModalClient;

pub fn not_implemented(command: &str) -> Result<()> {
    bail!("{command}: not yet implemented")
}

pub async fn env_name(client: &mut ModalClient, cli_env: Option<String>) -> Result<String> {
    if let Some(env) = cli_env
        && !env.trim().is_empty()
    {
        return Ok(env);
    }

    if let Some(env) = client.environment() {
        return Ok(env.to_string());
    }

    let environments = client.environments().list().await?;
    let mut environments: Vec<String> = environments
        .into_iter()
        .map(|item| item.name)
        .filter(|name| !name.trim().is_empty())
        .collect();

    environments.sort();
    environments.dedup();

    match environments.as_slice() {
        [] => bail!(
            "No environment specified and none found. Use --env or configure a default environment."
        ),
        [only] => Ok(only.clone()),
        _ => bail!(
            "Multiple environments found ({}). Use --env to select one.",
            environments.join(", ")
        ),
    }
}
