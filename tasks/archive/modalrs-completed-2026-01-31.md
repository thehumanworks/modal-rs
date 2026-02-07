# modalrs Completed Work (Archive)

Archived: 2026-01-31

This file captures completed modalrs milestones so the active roadmap (`tasks/MODALRS_ROADMAP.md`)
can stay focused on what remains.

## Completed (from `handoff.md`)

- [x] MODALRS-BASE-CLI
  - Built a `modal`-compatible CLI spine and subcommand tree.
  - Entrypoint: `modalctl/src/main.rs`
  - CLI definition: `modalctl/src/cli.rs`

- [x] MODALRS-CONFIG
  - Implemented config/env resolution and profile handling (Modal-style).
  - Commands: `modalctl/src/commands/config.rs`, `modalctl/src/commands/profile.rs`

- [x] MODALRS-TESTS
  - Added 39 CLI parsing + JSON output validation tests.
  - File: `modalctl/src/cli_tests.rs`

- [x] MODALRS-TUI-FOUNDATION
  - Implemented Ratatui scaffolding with 5 screens (Dashboard, Sandboxes, Volumes, Logs, Help).
  - Files: `modalctl/src/tui/app.rs`, `modalctl/src/tui/event.rs`, `modalctl/src/tui/ui.rs`, `modalctl/src/tui/mod.rs`
  - Launch: `modalrs tui`

## Partially Completed (blocked by SDK)

- [~] MODALRS-STORAGE
  - [x] `secret list/create/delete` (`modalctl/src/commands/secret.rs`)
  - [x] `volume list/create/delete/get/put/cp/rm` (`modalctl/src/commands/volume.rs`)
  - [ ] `dict *` (needs Rust SDK Dict service)
  - [ ] `queue *` (needs Rust SDK Queue service)

- [~] MODALRS-SANDBOX-EXT
  - [x] `sandbox create` (volume mount + optional cwd upload)
  - [x] `sandbox terminate`
  - [x] `sandbox exec`
  - [x] `sandbox list` (implemented SDK list + CLI)
  - [x] `sandbox logs` (implemented SDK log streaming + CLI)
  - [x] `sandbox wait` (implemented SDK wait + CLI)

## Newly Completed (2026-01-31)

- [x] MODALRS-SDK-001 Sandboxes list/wait/logs implemented in `crates/modal-rs/src/sandbox.rs`.
- [x] MODALRS-CLI-001/002/003 sandbox list/logs/wait wired in `modalctl/src/commands/sandbox.rs`.
- [x] MODALRS-SDK-004 Volume file removal implemented in `crates/modal-rs/src/volume.rs`.
- [x] MODALRS-CLI-004 `modalrs volume rm` wired in `modalctl/src/commands/volume.rs`.
