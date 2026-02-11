# modal-rs workspace

This repository is centered on the `modal-rs` Rust SDK crate.

- SDK crate: `crates/modal-rs`
- Parity roadmap: `tasks/ROADMAP.md`
- Architecture notes: `adrs/`

## Build and test

```bash
cargo fmt --all
cargo clippy -p modal-rs -- -D warnings
cargo test -p modal-rs
cargo build -p modal-rs --release
```
