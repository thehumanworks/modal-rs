# modal-rs

Unofficial Rust SDK for [Modal](https://modal.com).

## Install

```toml
[dependencies]
modal-rs = "0.1"
```

## Quick start

```rust,no_run
use modal_rs::{AppOptions, Image, ModalClient, SandboxOptions};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut client = ModalClient::connect().await?;
    let app = client
        .get_or_create_app("my-app", "main", AppOptions::create_if_missing())
        .await?;
    let image = Image::from_id("im-123");
    let sandbox = client.sandboxes().create(&app, &image, SandboxOptions::default()).await?;
    println!("Sandbox: {}", sandbox.id());
    Ok(())
}
```

## Build notes

This crate compiles Modal protobuf definitions during build via `build.rs`.
`protoc-bin-vendored` is used by default, so no system `protoc` install is required.

## Examples

Examples are in `examples/` and can be compiled with:

```bash
cargo check -p modal-rs --examples
```

## Repository docs

Top-level repository documentation lives in `../../docs/`:

- `../../docs/architecture/ARCHITECTURE.md`
- `../../docs/design-docs/`
- `../../docs/product-specs/`
