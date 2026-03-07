# modal-rs workspace

Rust workspace centered on the published `modal-rs` SDK crate.

## Repository map

- SDK crate: `crates/modal-rs/`
- Agent entrypoint map: `AGENTS.md`
- System-of-record docs: `docs/`
  - Architecture map: `docs/architecture/ARCHITECTURE.md`
  - Design docs + operating beliefs: `docs/design-docs/`
  - Product/parity specs: `docs/product-specs/`
  - Execution plans + debt tracking: `docs/exec-plans/`
  - Cross-SDK references: `docs/references/`
  - Quality scorecard: `docs/quality/QUALITY_SCORE.md`
- Architecture decisions: `crates/modal-rs/adrs/`

Current documentation intentionally focuses on the published `modal-rs` crate. `crates/agi` is
out of scope for this documentation set.

## Build and test

```bash
cargo fmt --all
cargo clippy -p modal-rs -- -D warnings
cargo test -p modal-rs
cargo build -p modal-rs --release
```

## Release automation

`modal-rs` publishes to crates.io from GitHub Actions when a push to `main` changes the version in
`crates/modal-rs/Cargo.toml`.

- Workflow: `.github/workflows/publish-modal-rs.yml`
- Helper: `scripts/modal-rs-version.sh`
- Required repository secret: `CARGO_REGISTRY_TOKEN`

If the version is unchanged, or that version is already on crates.io, the workflow exits without
publishing.
