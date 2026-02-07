//! Example: Invoke a deployed Modal function synchronously via `.remote()`.
//!
//! Prerequisites:
//! - You have Modal credentials configured (e.g. `~/.modal.toml`).
//! - You have deployed an app containing a function you can call.
//!
//! Usage:
//! ```bash
//! export MODAL_APP_NAME="my-deployed-app"
//! export MODAL_FUNCTION_NAME="square"
//! cargo run -p modal-rs --example remote_function -- 12
//! ```
//!
//! The positional arguments must be passed as a Rust tuple. For a single argument,
//! remember the trailing comma: `(12,)`.

use modal_rs::{FunctionFromNameOptions, ModalClient};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app_name = "modalrs-runner";
    let function_name = "exec";

    let arg = "ls -la";

    let mut client = ModalClient::connect().await?;
    let function = client
        .functions()
        .from_name(
            &app_name,
            &function_name,
            FunctionFromNameOptions::default(),
        )
        .await?;

    // Decode into a dynamic value so this example can work with many functions.
    let result: serde_pickle::Value = function
        .remote(&mut client, ("sb-dUYeC3zQJVFs29NfYqOyHz", arg))
        .await?;
    println!(
        "{}.{}({}) -> {:?}",
        function.app_name(),
        function.name(),
        arg,
        result
    );

    Ok(())
}
