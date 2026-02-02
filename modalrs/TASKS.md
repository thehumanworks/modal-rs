# modalrs Modal Shell Task List

Last updated: 2026-01-31

Legend: [x] done, [~] in progress, [ ] not started

## Current Prototype Flow (source: `modalrs/src/main.rs`)

- Parse a `modal`-compatible CLI (`modalrs/src/cli.rs`) and dispatch (`modalrs/src/main.rs`).
- Implemented: `config`, `profile`, `secret`, `volume`, `sandbox`, `tui`.
- Not implemented (stubs): `app`, `deploy`, `run`, `serve`, `shell`, `launch`, `container`, `environment`, `token`, `setup`.

## Phase 0 — Core Scaffolding (Ratatui + CLI spine)

- [x] MSH-000 Ratatui app scaffold: `app.rs` state, `ui.rs` renderer, `main.rs` entry using `ratatui::run`.
- [x] MSH-001 Event loop: key handling on press, resize handling, tick/render separation, and idle CPU throttling.
- [x] MSH-002 CLI spine: `modal`-compatible subcommand tree and dispatch wiring.
- [x] MSH-003 CLI parsing + JSON output validation tests (`modalrs/src/cli_tests.rs`).

## Phase 1 — Modal Operations (data layer + task runner)

- [x] MSH-010 Config/profile commands implemented (`modalrs/src/commands/config.rs`, `modalrs/src/commands/profile.rs`).
- [x] MSH-011 Secrets commands implemented (`modalrs/src/commands/secret.rs`).
- [x] MSH-012 Volume commands (`modalrs/src/commands/volume.rs`).
- [x] MSH-013 Sandbox commands (`modalrs/src/commands/sandbox.rs`).
- [ ] MSH-014 Dict commands (blocked by SDK) (`modalrs/src/commands/dict.rs`).
- [ ] MSH-015 Queue commands (blocked by SDK) (`modalrs/src/commands/queue.rs`).

## Phase 2 — TUI Screens (task-driven UX)

- [x] MSH-020 TUI scaffold + navigation (`modalrs/src/tui/`).
- [ ] MSH-021 Sandboxes screen: list + filters + terminate/exec actions.
- [ ] MSH-022 Volumes screen: browse + upload progress + copy/delete actions.
- [ ] MSH-023 Logs + output: streaming stdout/stderr with paging and export.

## Phase 3 — CLI Parity + Missing Features vs `modal` CLI

- [ ] MSH-030 Map `modal --help` commands to parity goals; document gaps and new commands.
- [ ] MSH-031 Add sandbox utilities absent in `modal` CLI (create/list/terminate/exec/tail logs).

## Phase 4 — Quality, Testing, Packaging

- [ ] MSH-040 Add buffer-based UI tests for key screens.
- [ ] MSH-041 Add unit tests for config parsing + task planner.
- [ ] MSH-042 Add release packaging and CI checks (fmt/clippy/test).

## Top Priority (User-Reported)

- [x] MSH-050 Fix `modalrs shell` exit handling: typing `exit` should terminate cleanly without requiring Ctrl+C.
- [ ] MSH-051 Local files: add CLI support to copy local files into sandboxes and volumes (modalrs-only extension).
- [ ] MSH-052 Multiple volume mounts: accept repeated `--volume` args in sandbox create with required `mount-path:volume-name` format.
