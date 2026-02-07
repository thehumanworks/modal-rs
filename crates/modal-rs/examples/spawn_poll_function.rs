//! Example: Invoke a deployed Modal function asynchronously via `.spawn()` and `.poll()`.
//!
//! Prerequisites:
//! - You have Modal credentials configured (e.g. `~/.modal.toml`).
//! - You have deployed an app containing a function you can call.
//!
//! Usage:
//! ```bash
//! export MODAL_APP_NAME="my-deployed-app"
//! export MODAL_FUNCTION_NAME="square"
//! cargo run -p modal-rs --example spawn_poll_function -- 12
//! ```
//!
//! This example spawns a call, then polls once per second until the result is ready.

use std::time::Duration;

use modal_rs::{FunctionFromNameOptions, ModalClient};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app_name = std::env::var("MODAL_APP_NAME").unwrap_or_else(|_| "modalrs-runner".to_string());
    let function_name =
        std::env::var("MODAL_FUNCTION_NAME").unwrap_or_else(|_| "codex_exec".to_string());

    let arg = (
        "sb-dUYeC3zQJVFs29NfYqOyHz",
        "Write a haiku about pigeons, flying under the sun.",
        "gpt-5.3-codex",
        "low",
        None::<&str>,
        true,
        true,
        false,
        None::<&str>,
        7200,
        "/workdir",
    );

    let mut client = ModalClient::connect().await?;
    let function = client
        .functions()
        .from_name(
            &app_name,
            &function_name,
            FunctionFromNameOptions::default(),
        )
        .await?;

    let mut call = function.spawn(&mut client, arg).await?;
    println!(
        "spawned {}.{}({:#?}) -> call_id={}...",
        function.app_name(),
        function.name(),
        arg,
        call.id()
    );

    loop {
        match call.poll::<serde_pickle::Value>(&mut client).await? {
            Some(result) => {
                println!("call_id={} finished -> {:?}", call.id(), result);
                break;
            }
            None => {
                println!("call_id={} pending...", call.id());
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
    }

    Ok(())
}
