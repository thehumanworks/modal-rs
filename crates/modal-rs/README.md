# modal-rs

Unofficial Rust SDK for [Modal](https://modal.com).

## Install

```toml
[dependencies]
modal-rs = "0.1"
```

## Proto compilation

This crate compiles Modal protobuf definitions during build via `build.rs`.
Ensure `protoc` is available on `PATH`.

## Examples

Examples are in `examples/` and can be compiled with:

```bash
cargo check -p modal-rs --examples
```
