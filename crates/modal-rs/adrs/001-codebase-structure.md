# ADR-001: Codebase Structure

**Status:** Superseded by ADR-004  
**Date:** 2026-01-29

## Context

We needed a Rust SDK for Modal.com that could be published independently while living in a
workspace.

## Decision

Use a **Cargo workspace** centered on `crates/modal-rs`:

```
modal-rs/
├── crates/modal-rs/         # Main SDK library (published crate)
├── docs/                    # System-of-record documentation
└── crates/modal-rs/adrs/    # ADR history for SDK decisions
```

### Rationale

1. **Separation of concerns** - SDK code remains isolated from non-SDK artifacts
2. **Clean publishing** - `modal-rs` can be published directly from the workspace
3. **Shared dependencies** - workspace-level dependency/version management
4. **Agent legibility** - docs and ADRs are colocated with code for discoverability

## Consequences

- Must run `cargo build -p modal-rs` to build just the SDK
- Proto files live inside the SDK crate (`crates/modal-rs/src/*.proto`)
- Documentation layout and operating model were further formalized in ADR-004.
