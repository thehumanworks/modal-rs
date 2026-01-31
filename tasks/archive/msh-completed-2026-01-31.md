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
  - [x] `volume list/create/delete/get/put/cp` (`msh/src/commands/volume.rs`)
  - [ ] `volume rm` (needs Rust SDK wrapper for `VolumeRemoveFile{,2}`)
  - [ ] `dict *` (needs Rust SDK Dict service)
  - [ ] `queue *` (needs Rust SDK Queue service)

- [~] MSH-SANDBOX-EXT
  - [x] `sandbox create` (volume mount + optional cwd upload)
  - [x] `sandbox terminate`
  - [x] `sandbox exec`
  - [ ] `sandbox list` (needs Rust SDK Sandbox list)
  - [ ] `sandbox logs` (needs Rust SDK log streaming)
  - [ ] `sandbox wait` (needs Rust SDK wait w/ exit code)

