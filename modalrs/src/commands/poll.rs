use std::time::Duration;

use anyhow::Result;
use clap::Args;
use modal_rs::{FunctionCall, ModalClient};

use crate::commands::output::OutputStyle;

#[derive(Args)]
pub struct PollArgs {
    #[arg(help = "Function call ID to poll (e.g. fc-...)")]
    pub function_call_id: String,

    #[arg(long, help = "Wait until the function call completes")]
    pub wait_until_complete: bool,

    #[arg(
        long,
        default_value = "1",
        help = "Polling interval in seconds (used with --wait-until-complete)"
    )]
    pub interval: u64,

    #[arg(
        long,
        help = "Timeout in seconds (used with --wait-until-complete)"
    )]
    pub timeout: Option<u64>,

    #[arg(long, help = "Output as JSON")]
    pub json: bool,
}

pub async fn run(args: PollArgs, _env: Option<String>) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let mut call = FunctionCall::from_id(&mut client, &args.function_call_id).await?;
    let out = OutputStyle::stdout();

    let deadline = args
        .timeout
        .map(|t| tokio::time::Instant::now() + Duration::from_secs(t));

    if args.wait_until_complete {
        loop {
            if let Some(dl) = deadline
                && tokio::time::Instant::now() >= dl
            {
                if args.json {
                    let output = serde_json::json!({
                        "function_call_id": args.function_call_id,
                        "status": "timeout",
                    });
                    println!("{}", serde_json::to_string_pretty(&output)?);
                } else {
                    println!(
                        "{} {} timed out",
                        out.warning("Timeout"),
                        out.accent(&args.function_call_id)
                    );
                }
                anyhow::bail!("poll timed out after {} seconds", args.timeout.unwrap());
            }

            match call.poll::<serde_json::Value>(&mut client).await? {
                Some(result) => {
                    if args.json {
                        let output = serde_json::json!({
                            "function_call_id": args.function_call_id,
                            "status": "complete",
                            "result": result,
                        });
                        println!("{}", serde_json::to_string_pretty(&output)?);
                    } else {
                        println!(
                            "{} {} -> {:?}",
                            out.success("Complete"),
                            out.accent(&args.function_call_id),
                            result
                        );
                    }
                    return Ok(());
                }
                None => {
                    if !args.json {
                        println!(
                            "{} {} pending...",
                            out.subtle("Polling"),
                            out.accent(&args.function_call_id)
                        );
                    }
                    tokio::time::sleep(Duration::from_secs(args.interval)).await;
                }
            }
        }
    } else {
        match call.poll::<serde_json::Value>(&mut client).await? {
            Some(result) => {
                if args.json {
                    let output = serde_json::json!({
                        "function_call_id": args.function_call_id,
                        "status": "complete",
                        "result": result,
                    });
                    println!("{}", serde_json::to_string_pretty(&output)?);
                } else {
                    println!(
                        "{} {} -> {:?}",
                        out.success("Complete"),
                        out.accent(&args.function_call_id),
                        result
                    );
                }
            }
            None => {
                if args.json {
                    let output = serde_json::json!({
                        "function_call_id": args.function_call_id,
                        "status": "pending",
                    });
                    println!("{}", serde_json::to_string_pretty(&output)?);
                } else {
                    println!(
                        "{} {} pending",
                        out.subtle("Pending"),
                        out.accent(&args.function_call_id)
                    );
                }
            }
        }
        Ok(())
    }
}
