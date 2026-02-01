# msh (Modal Rust CLI) Integration Roadmap

Last updated: 2026-01-31

Legend: [x] done, [~] in progress, [ ] not started

This roadmap tracks **msh** (the Rust `modal`-compatible CLI + TUI in `msh/`) and the
SDK work in `crates/modal-rs/` required to make the CLI features real.

For completed work, see `tasks/archive/msh-completed-2026-01-31.md`.

## Current State (from `handoff.md`)

Implemented:
- CLI: `config`, `profile`, `secret`, `volume` (partial), `sandbox` (partial), `tui`
- Tests: CLI parsing + JSON output validation (`msh/src/cli_tests.rs`)
- TUI scaffold: 5 screens + event loop (`msh/src/tui/`)

Known gaps:
- `msh dict *` and `msh queue *` (SDK missing Dict/Queue services)
- Many `modal`-style command groups are still stubs (`msh/src/commands/*` uses `not_implemented`)

## Priority 0 — SDK Blockers (Unblock msh)

- [x] MSH-SDK-001 Sandboxes: implement list + wait + log streaming in Rust SDK.
  - Files: `crates/modal-rs/src/sandbox.rs` (+ optional new `crates/modal-rs/src/streams.rs`)
  - Roadmap refs: `SAN-003`, `SAN-004`, `SAN-004A` in `tasks/ROADMAP.md`
  - Unblocks: `msh sandbox list`, `msh sandbox wait`, `msh sandbox logs`

- [ ] MSH-SDK-002 Queues: implement Queue service + operations in Rust SDK.
  - Files: `crates/modal-rs/src/queue.rs` (new), `crates/modal-rs/src/client.rs`
  - Roadmap refs: `QUE-001`, `QUE-002` in `tasks/ROADMAP.md`
  - Unblocks: `msh queue *`

- [ ] MSH-SDK-003 Dicts: implement Dict service + operations in Rust SDK.
  - Files: `crates/modal-rs/src/dict.rs` (new), `crates/modal-rs/src/client.rs`
  - Roadmap refs: `DCT-001`, `DCT-002` in `tasks/ROADMAP.md`
  - Unblocks: `msh dict *`

- [x] MSH-SDK-004 Volumes: implement file removal wrapper(s) in Rust SDK (v1 + v2).
  - Files: `crates/modal-rs/src/volume.rs`
  - Roadmap refs: `VOL-EXTRA-002` in `tasks/ROADMAP.md`
  - Unblocks: `msh volume rm`

## Priority 1 — CLI: Wire Subcommands To SDK

- [x] MSH-CLI-001 Implement `msh sandbox list` output + `--json`.
  - File: `msh/src/commands/sandbox.rs`

- [x] MSH-CLI-002 Implement `msh sandbox logs` streaming (timestamps + follow).
  - File: `msh/src/commands/sandbox.rs`

- [x] MSH-CLI-003 Implement `msh sandbox wait` (timeout + exit code handling).
  - File: `msh/src/commands/sandbox.rs`

- [x] MSH-CLI-004 Implement `msh volume rm` (recursive).
  - File: `msh/src/commands/volume.rs`

- [~] MSH-CLI-007 Implement `msh shell` interactive PTY (sandbox ID attach).
  - File: `msh/src/commands/shell.rs`
  - TODO: support container IDs and module/file refs.

- [ ] MSH-CLI-008 Fix `msh shell` exit handling (no Ctrl+C after `exit`).
  - File: `msh/src/commands/shell.rs`

- [ ] MSH-CLI-009 Local file copy helpers (msh-only): upload into sandbox and volumes.
  - Files: `msh/src/commands/sandbox.rs`, `msh/src/commands/volume.rs`

- [ ] MSH-CLI-010 Multiple volume mounts in sandbox create using `--volume mount:path` format.
  - File: `msh/src/commands/sandbox.rs`

- [ ] MSH-CLI-005 Implement `msh dict *`:
  - create, list (`--json`), clear (`--yes`), delete (`--allow-missing`, `--yes`), get, items (`--all`, `--repr`, `--json`)
  - File: `msh/src/commands/dict.rs`

- [ ] MSH-CLI-006 Implement `msh queue *`:
  - create, delete (`--allow-missing`, `--yes`), list (`--json`), clear (`--partition`, `--all`, `--yes`), peek, len
  - File: `msh/src/commands/queue.rs`

## Priority 2 — Quality (Tests + UX)

- [ ] MSH-QA-001 Add SDK unit tests for Sandboxes/Volumes/Queues/Dicts.
  - Files: `crates/modal-rs/src/{sandbox.rs,volume.rs,queue.rs,dict.rs}`

- [ ] MSH-QA-002 Add credentialed integration tests (ignored or feature-gated).
  - Files: `msh/tests/*` or `crates/modal-rs/tests/*`

- [ ] MSH-UX-001 Ensure `--json` output schema is stable across all implemented subcommands.
  - Files: `msh/src/commands/*.rs`, `msh/src/cli_tests.rs`

## Priority 3 — TUI: Real Data

- [~] MSH-TUI-001 Sandboxes screen uses live sandbox list + terminate + exec.
  - Done: live list + PTY enter.
  - Remaining: terminate action.
  - Files: `msh/src/tui/app.rs`, `msh/src/tui/ui.rs`

- [~] MSH-TUI-002 Volumes screen uses live volume list + browse + upload progress.
  - Done: live list + delete + download.
  - Remaining: browse + upload progress.
  - Files: `msh/src/tui/app.rs`, `msh/src/tui/ui.rs`

- [ ] MSH-TUI-004 Volume browser (list + preview without download).
  - Behavior: Enter on a volume opens `/` listing; Enter on a directory lists it; Enter on a file renders contents in a viewer (preserve formatting); Left-arrow/Backspace goes up a directory; Esc returns to volumes list.
  - Files:
    - `msh/src/tui/app.rs` (browser state, path stack, selection, input handling)
    - `msh/src/tui/ui.rs` (directory list + file viewer rendering + footer hints)
    - `msh/src/tui/backend.rs` + `msh/src/tui/mod.rs` (list files + fetch file content commands)
    - `crates/modal-rs/src/volume.rs` (add list-files helper using VolumeListFiles2/VolumeListFiles)
  - Tests:
    - App state: enter volume -> root listing; enter dir -> path stack updates; backspace/left pops; esc returns to volume list.
    - File preview: empty file, utf-8 file, non-utf8/binary file -> show warning; large file truncation/scroll behavior.
    - Backend: list files returns entries sorted (dir-first) and preserves selection on refresh.
  - Sources:
    - Modal Python/Go/JS SDK volume list/browse implementations (see `tasks/resources/` and modal-labs SDK repos referenced in `crates/modal-rs/AGENTS.md`).
    - Modal API proto for VolumeListFiles2/FileEntry (`crates/modal-rs/src/api.proto`).

- [ ] MSH-TUI-003 Logs screen streams stdout/stderr and supports paging/export.
  - Files: `msh/src/tui/app.rs`, `msh/src/tui/ui.rs`
