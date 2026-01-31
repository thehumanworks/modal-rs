# msh Completed Work (Archive)

Archived: 2026-01-31

This file captures completed msh milestones so the active roadmap (`tasks/MSH_ROADMAP.md`)
can stay focused on what remains.

## Completed (from `handoff.md`)

- [x] MSH-BASE-CLI
  - Built a `modal`-compatible CLI spine and subcommand tree.
  - Entrypoint: `msh/src/main.rs`
  - CLI definition: `msh/src/cli.rs`

- [x] MSH-CONFIG
  - Implemented config/env resolution and profile handling (Modal-style).
  - Commands: `msh/src/commands/config.rs`, `msh/src/commands/profile.rs`

- [x] MSH-TESTS
  - Added 39 CLI parsing + JSON output validation tests.
  - File: `msh/src/cli_tests.rs`

- [x] MSH-TUI-FOUNDATION
  - Implemented Ratatui scaffolding with 5 screens (Dashboard, Sandboxes, Volumes, Logs, Help).
  - Files: `msh/src/tui/app.rs`, `msh/src/tui/event.rs`, `msh/src/tui/ui.rs`, `msh/src/tui/mod.rs`
  - Launch: `msh tui`

## Partially Completed (blocked by SDK)

- [~] MSH-STORAGE
  - [x] `secret list/create/delete` (`msh/src/commands/secret.rs`)
  - [x] `volume list/create/delete/get/put/cp/rm` (`msh/src/commands/volume.rs`)
  - [ ] `dict *` (needs Rust SDK Dict service)
  - [ ] `queue *` (needs Rust SDK Queue service)

- [~] MSH-SANDBOX-EXT
  - [x] `sandbox create` (volume mount + optional cwd upload)
  - [x] `sandbox terminate`
  - [x] `sandbox exec`
  - [x] `sandbox list` (implemented SDK list + CLI)
  - [x] `sandbox logs` (implemented SDK log streaming + CLI)
  - [x] `sandbox wait` (implemented SDK wait + CLI)

## Newly Completed (2026-01-31)

- [x] MSH-SDK-001 Sandboxes list/wait/logs implemented in `crates/modal-rs/src/sandbox.rs`.
- [x] MSH-CLI-001/002/003 sandbox list/logs/wait wired in `msh/src/commands/sandbox.rs`.
- [x] MSH-SDK-004 Volume file removal implemented in `crates/modal-rs/src/volume.rs`.
- [x] MSH-CLI-004 `msh volume rm` wired in `msh/src/commands/volume.rs`.
