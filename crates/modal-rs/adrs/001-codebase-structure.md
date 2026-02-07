# ADR-001: Codebase Structure

**Status:** Accepted  
**Date:** 2026-01-29

## Context

We need a Rust SDK for Modal.com that can be used both as a library by other projects and as a development sandbox for testing.

## Decision

Use a **Cargo workspace** with multiple crates:

```
modal-rs/
├── crates/modal-rs/     # Main SDK library (published crate)
├── examples/boxed/      # Example usage
└── src/agi/             # Development sandbox (not published)
```

### Rationale

1. **Separation of concerns** - SDK code is isolated from examples/tests
2. **Clean publishing** - Only `modal-rs` crate gets published to crates.io
3. **Shared dependencies** - Workspace inherits versions in root `Cargo.toml`
4. **Fast iteration** - Dev sandboxes can test SDK changes without publishing

## Consequences

- Must run `cargo build -p modal-rs` to build just the SDK
- Examples import `modal-rs` as a path dependency
- Proto files live inside the SDK crate (`crates/modal-rs/src/*.proto`)
