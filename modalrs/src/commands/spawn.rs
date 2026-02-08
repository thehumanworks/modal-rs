use anyhow::Result;
use clap::Args;
use modal_rs::{FunctionFromNameOptions, ModalClient};

use crate::commands::output::OutputStyle;

#[derive(Args)]
pub struct SpawnArgs {
    #[arg(long, help = "App name containing the function")]
    pub app: String,

    #[arg(long, help = "Function name to invoke")]
    pub function: String,

    #[arg(long, help = "Output as JSON")]
    pub json: bool,

    #[arg(
        trailing_var_arg = true,
        help = "Arguments to pass to function (as JSON values)"
    )]
    pub args: Vec<String>,
}

pub async fn run(args: SpawnArgs, env: Option<String>) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let env_name = super::env_name(&mut client, env).await?;

    let function = client
        .functions()
        .from_name(
            &args.app,
            &args.function,
            FunctionFromNameOptions::default().with_environment_name(&env_name),
        )
        .await?;

    // Parse CLI args as a JSON array, then spawn with it
    let parsed_args: Vec<serde_json::Value> = args
        .args
        .iter()
        .map(|a| serde_json::from_str(a).unwrap_or_else(|_| serde_json::Value::String(a.clone())))
        .collect();

    let call = function.spawn(&mut client, &parsed_args).await?;

    if args.json {
        let output = serde_json::json!({
            "function_call_id": call.id(),
            "app": args.app,
            "function": args.function,
        });
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        let out = OutputStyle::stdout();
        println!(
            "{} {}.{}() -> {}",
            out.success("Spawned"),
            args.app,
            args.function,
            out.accent(call.id())
        );
    }

    Ok(())
}
