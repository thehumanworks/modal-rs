# Repository Guidelines

## Workspace layout

This repository is a Rust **workspace**.

- `Cargo.toml`: workspace manifest (`edition = "2024"`).
- `crates/modal-rs/`: main SDK crate.
- `agi/`: small dev harness / scratch crate.
- `tasks/`: parity roadmap and reference notes.
  - `tasks/ROADMAP.md` is the source of truth for parity work.
  - `tasks/resources/` contains cross-SDK reference docs.
- `adrs/`: architecture decision records.

## Build, test, lint

Common commands:

- `cargo build -p modal-rs`
- `cargo test -p modal-rs`
- `cargo fmt --all`
- `cargo clippy -p modal-rs -- -D warnings`

Note: protobuf compilation typically requires `protoc` available on `PATH`.

## Security & configuration

Do not commit secrets.

Modal auth is resolved from `~/.modal.toml` (or `MODAL_CONFIG_PATH`) with profile selection
and environment overrides:

- `MODAL_CONFIG_PATH` overrides the config file path.
- `MODAL_PROFILE` selects a profile; otherwise the first profile with `active = true` is used
  (fallback: the first profile in the file).
- Environment variable overrides (highest precedence):
  - `MODAL_SERVER_URL`
  - `MODAL_TOKEN_ID`
  - `MODAL_TOKEN_SECRET`
  - `MODAL_ENVIRONMENT`
  - `MODAL_IMAGE_BUILDER_VERSION`
  - `MODAL_LOGLEVEL`
  - `MODAL_TASK_COMMAND_ROUTER_INSECURE`

Example `~/.modal.toml`:

```toml
[default]
token_id = "…"
token_secret = "…"
active = true
```

## Testing guidance

- Prefer unit tests colocated with modules via `#[cfg(test)] mod tests { ... }`.
- Keep tests deterministic and offline when possible.
- If integration tests requiring real Modal credentials are added, gate them behind an `ignored`
  test or a feature flag.

## Protobuf & gRPC

- Protos live in `crates/modal-rs/src/*.proto`.
- `crates/modal-rs/build.rs` compiles protobuf into `OUT_DIR` at build time.
- Do not edit generated code; modify `.proto` files instead.

## Roadmap tracking

Update `tasks/ROADMAP.md` as features are implemented, including marking tasks as `[x]` / `[~]`
and adding follow-up tasks when necessary.

## msh notes

- Modal shell task list: `msh/TASKS.md`
- msh `secret create` currently uses `modal_rs::SecretService::from_map`, which creates an *ephemeral* secret; named secret creation still needs SDK support.

## Knowledge

- Ratatui 0.30 notes for TUI scaffolding: `.codex/knowledge/ratatui-0.30-notes.md`

## Specs & Automation

- CLI parity specs live under `specs/` (see `specs/README.md`).
- Codex automation loop: `codex-loop.sh` consumes `specs/task-queue.md`.
