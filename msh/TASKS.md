# msh Modal Shell Task List

Last updated: 2026-01-30

Legend: [x] done, [~] in progress, [ ] not started

## Current Prototype Flow (source: `msh/src/main.rs`)

- Connect to Modal.
- Resolve app + image by name/id.
- Ensure named volume (v2) and upload a file.
- Create N sandboxes with a volume mount.
- (Missing) Terminate sandboxes and clean up.

## Phase 0 — Core Scaffolding (Ratatui + CLI spine)

- [x] MSH-000 Ratatui app scaffold: `app.rs` state, `ui.rs` renderer, `main.rs` entry using `ratatui::run`.
- [x] MSH-001 Event loop: key handling on press, resize handling, tick/render separation, and idle CPU throttling.
- [x] MSH-002 CLI spine: parse args for `--list`, `--run`, `--help` with subcommands for sandboxes/volumes.

## Phase 1 — Modal Operations (data layer + task runner)

- [ ] MSH-010 Config resolution: env/CLI overrides for app/env/image/volume/workdir/timeouts/concurrency.
- [ ] MSH-011 Volume operations: create/from_name, upload file(s), upload directory tree, overwrite policy.
- [ ] MSH-012 Sandbox operations: create, list, terminate, exec; include name + app scoping.
- [ ] MSH-013 Lifecycle tracking: capture created sandbox IDs and add explicit cleanup/terminate task.
- [ ] MSH-014 Concurrency controls: limit concurrent sandbox creates + volume uploads.

## Phase 2 — TUI Screens (task-driven UX)

- [ ] MSH-020 Shell dashboard: header/body/footer layout, status bar, key hints.
- [ ] MSH-021 Sandboxes screen: list + filters + terminate/exec actions.
- [ ] MSH-022 Volumes screen: browse, upload progress, copy/delete actions.
- [ ] MSH-023 Logs + output: streaming stdout/stderr with paging and export.

## Phase 3 — CLI Parity + Missing Features vs `modal` CLI

- [ ] MSH-030 Map `modal --help` commands to parity goals; document gaps and new commands.
- [ ] MSH-031 Add sandbox utilities absent in `modal` CLI (create/list/terminate/exec/tail logs).

## Phase 4 — Quality, Testing, Packaging

- [ ] MSH-040 Add buffer-based UI tests for key screens.
- [ ] MSH-041 Add unit tests for config parsing + task planner.
- [ ] MSH-042 Add release packaging and CI checks (fmt/clippy/test).
