# modalrs (Modal Rust CLI) Integration Roadmap

Last updated: 2026-01-31

Legend: [x] done, [~] in progress, [ ] not started

This roadmap tracks **modalrs** (the Rust `modal`-compatible CLI + TUI in `modalrs/`) and the
SDK work in `crates/modal-rs/` required to make the CLI features real.

For completed work, see `tasks/archive/modalrs-completed-2026-01-31.md`.

## Current State (from `handoff.md`)

Implemented:
- CLI: `config`, `profile`, `secret`, `volume` (partial), `sandbox` (partial), `tui`
- Tests: CLI parsing + JSON output validation (`modalrs/src/cli_tests.rs`)
- TUI scaffold: screens + event loop (`modalrs/src/tui/`)

Known gaps:
- `modalrs dict *` and `modalrs queue *` (SDK missing Dict/Queue services)
- Many `modal`-style command groups are still stubs (`modalrs/src/commands/*` uses `not_implemented`)

## Priority 0 — SDK Blockers (Unblock modalrs)

- [x] MODALRS-SDK-001 Sandboxes: implement list + wait + log streaming in Rust SDK.
  - Files: `crates/modal-rs/src/sandbox.rs` (+ optional new `crates/modal-rs/src/streams.rs`)
  - Roadmap refs: `SAN-003`, `SAN-004`, `SAN-004A` in `tasks/ROADMAP.md`
  - Unblocks: `modalrs sandbox list`, `modalrs sandbox wait`, `modalrs sandbox logs`

- [ ] MODALRS-SDK-002 Queues: implement Queue service + operations in Rust SDK.
  - Files: `crates/modal-rs/src/queue.rs` (new), `crates/modal-rs/src/client.rs`
  - Roadmap refs: `QUE-001`, `QUE-002` in `tasks/ROADMAP.md`
  - Unblocks: `modalrs queue *`

- [ ] MODALRS-SDK-003 Dicts: implement Dict service + operations in Rust SDK.
  - Files: `crates/modal-rs/src/dict.rs` (new), `crates/modal-rs/src/client.rs`
  - Roadmap refs: `DCT-001`, `DCT-002` in `tasks/ROADMAP.md`
  - Unblocks: `modalrs dict *`

- [x] MODALRS-SDK-004 Volumes: implement file removal wrapper(s) in Rust SDK (v1 + v2).
  - Files: `crates/modal-rs/src/volume.rs`
  - Roadmap refs: `VOL-EXTRA-002` in `tasks/ROADMAP.md`
  - Unblocks: `modalrs volume rm`

- [x] MODALRS-SDK-005 Sandboxes: implement sandbox filesystem wrappers (ContainerFilesystemExec).
  - Files: `crates/modal-rs/src/sandbox_filesystem.rs`, `crates/modal-rs/src/sandbox.rs`
  - Roadmap refs: `SFS-001` in `tasks/ROADMAP.md`
  - Notes: added filesystem wrapper + unit tests
  - Unblocks: `modalrs sandbox ls|mkdir|rm|get|put|cp` (no Volume required)

## Priority 1 — CLI: Wire Subcommands To SDK

- [x] MODALRS-CLI-001 Implement `modalrs sandbox list` output + `--json`.
  - File: `modalrs/src/commands/sandbox.rs`

- [x] MODALRS-CLI-002 Implement `modalrs sandbox logs` streaming (timestamps + follow).
  - File: `modalrs/src/commands/sandbox.rs`

- [x] MODALRS-CLI-003 Implement `modalrs sandbox wait` (timeout + exit code handling).
  - File: `modalrs/src/commands/sandbox.rs`

- [x] MODALRS-CLI-004 Implement `modalrs volume rm` (recursive).
  - File: `modalrs/src/commands/volume.rs`

- [~] MODALRS-CLI-007 Implement `modalrs shell` interactive PTY (sandbox ID attach).
  - File: `modalrs/src/commands/shell.rs`
  - TODO: support container IDs and module/file refs.

- [ ] MODALRS-CLI-008 Fix `modalrs shell` exit handling (no Ctrl+C after `exit`).
  - File: `modalrs/src/commands/shell.rs`

- [x] MODALRS-CLI-009 Sandbox filesystem transfers (no Volume required): `ls/mkdir/rm/get/put/cp`.
  - Spec: `specs/modalrs-sandbox-filesystem.md`
  - Files: `modalrs/src/commands/sandbox.rs` (+ shared helpers if needed)
  - Depends on: `MODALRS-SDK-005` (`SFS-001`)
  - Notes: added sandbox fs commands, parsing tests, and ignored round-trip test
  - DoD:
    - `modalrs sandbox put` uploads file/dir with `--force` overwrite
    - `modalrs sandbox get` downloads file/dir with `--recursive` and `--force`
    - `modalrs sandbox rm` deletes paths with `--recursive`
    - `modalrs sandbox ls` and `mkdir --parents` work reliably
    - Add CLI parsing tests; add ignored integration test for round-trip directory copy

- [ ] MODALRS-CLI-010 Multiple volume mounts in sandbox create using `--volume mount:path` format.
  - File: `modalrs/src/commands/sandbox.rs`

- [ ] MODALRS-CLI-005 Implement `modalrs dict *`:
  - create, list (`--json`), clear (`--yes`), delete (`--allow-missing`, `--yes`), get, items (`--all`, `--repr`, `--json`)
  - File: `modalrs/src/commands/dict.rs`

- [ ] MODALRS-CLI-006 Implement `modalrs queue *`:
  - create, delete (`--allow-missing`, `--yes`), list (`--json`), clear (`--partition`, `--all`, `--yes`), peek, len
  - File: `modalrs/src/commands/queue.rs`

## Priority 2 — Quality (Tests + UX)

- [ ] MODALRS-QA-001 Add SDK unit tests for Sandboxes/Volumes/Queues/Dicts.
  - Files: `crates/modal-rs/src/{sandbox.rs,volume.rs,queue.rs,dict.rs}`

- [ ] MODALRS-QA-002 Add credentialed integration tests (ignored or feature-gated).
  - Files: `modalrs/tests/*` (if added) or `crates/modal-rs/tests/*`

- [ ] MODALRS-UX-001 Ensure `--json` output schema is stable across all implemented subcommands.
  - Files: `modalrs/src/commands/*.rs`, `modalrs/src/cli_tests.rs`

## Priority 3 — TUI: Real Data

- [~] MODALRS-TUI-001 Sandboxes screen uses live sandbox list + terminate + exec.
  - Done: live list + PTY enter.
  - Remaining: terminate action.
  - Files: `modalrs/src/tui/app.rs`, `modalrs/src/tui/ui.rs`

- [~] MODALRS-TUI-002 Volumes screen uses live volume list + browse + upload progress.
  - Done: live list + delete + download.
  - Remaining: browse + upload progress.
  - Files: `modalrs/src/tui/app.rs`, `modalrs/src/tui/ui.rs`

- [ ] MODALRS-TUI-004 Volume browser (list + preview without download).
  - Behavior: Enter on a volume opens `/` listing; Enter on a directory lists it; Enter on a file renders contents in a viewer (preserve formatting); Left-arrow/Backspace goes up a directory; Esc returns to volumes list.
  - Files:
    - `modalrs/src/tui/app.rs` (browser state, path stack, selection, input handling)
    - `modalrs/src/tui/ui.rs` (directory list + file viewer rendering + footer hints)
    - `modalrs/src/tui/backend.rs` + `modalrs/src/tui/mod.rs` (list files + fetch file content commands)
    - `crates/modal-rs/src/volume.rs` (add list-files helper using VolumeListFiles2/VolumeListFiles)
  - Tests:
    - App state: enter volume -> root listing; enter dir -> path stack updates; backspace/left pops; esc returns to volume list.
    - File preview: empty file, utf-8 file, non-utf8/binary file -> show warning; large file truncation/scroll behavior.
    - Backend: list files returns entries sorted (dir-first) and preserves selection on refresh.
  - Sources:
    - Modal Python/Go/JS SDK volume list/browse implementations (see `tasks/resources/` and modal-labs SDK repos referenced in `crates/modal-rs/AGENTS.md`).
    - Modal API proto for VolumeListFiles2/FileEntry (`crates/modal-rs/src/api.proto`).

- [ ] MODALRS-TUI-003 Logs screen streams stdout/stderr and supports paging/export.
  - Files: `modalrs/src/tui/app.rs`, `modalrs/src/tui/ui.rs`
