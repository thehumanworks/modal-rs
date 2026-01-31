# Handoff (2026-01-31)

## What this repo is
- Rust workspace for Modal parity work.
- `crates/modal-rs/`: Rust SDK for Modal API.
- `msh/`: Modal-like CLI + TUI written in Rust (extra sandbox utilities).
- `tasks/ROADMAP.md`: SDK parity source of truth.
- `tasks/MSH_ROADMAP.md`: msh-specific roadmap.

## What was just completed
- Implemented sandbox list, wait, and log streaming in the SDK.
  - Files: `crates/modal-rs/src/sandbox.rs`, `crates/modal-rs/src/error.rs`, `crates/modal-rs/src/lib.rs`.
  - Added types: `SandboxListOptions`, `SandboxInfo`, `SandboxLogsOptions`, `SandboxLogsStream`,
    `SandboxLogEntry`, `SandboxWaitResult`, `SandboxLogFileDescriptor`, `SandboxTag`,
    and typed `Error::SandboxTimeout`.
- Wired `msh sandbox list|logs|wait` to the SDK.
  - File: `msh/src/commands/sandbox.rs`.
- Implemented volume file removal (v1/v2) in SDK and wired `msh volume rm`.
  - Files: `crates/modal-rs/src/volume.rs`, `crates/modal-rs/src/lib.rs`, `msh/src/commands/volume.rs`.

## How to use (msh)
- `msh sandbox list [--app NAME] [--json]`
- `msh sandbox logs ID [--timestamps] [--follow]`
- `msh sandbox wait ID [--timeout SECS]`
- `msh volume rm VOLUME_NAME REMOTE_PATH [--recursive]`

## Behavior notes
- `msh sandbox logs` requests `FileDescriptor::Unspecified` and filters to stdout/stderr; INFO logs are skipped.
- `msh sandbox wait` maps `GenericStatus::Timeout` and `GenericStatus::IdleTimeout` to `Error::SandboxTimeout`.
- When `wait` returns a non-zero exit code, msh exits with that code.

## Remaining work (next priorities)
1) Dicts + Queues
   - Implement SDK services (`DCT-001/002`, `QUE-001/002`) in new `dict.rs`/`queue.rs` and wire client exports.
   - Implement `msh dict *` and `msh queue *` in `msh/src/commands/`.
2) TUI data wiring
   - Sandboxes list + logs screens need live data (`msh/src/tui/`).

## Where to look first
- SDK: `crates/modal-rs/src/sandbox.rs`, `crates/modal-rs/src/volume.rs`
- CLI: `msh/src/commands/sandbox.rs`, `msh/src/commands/volume.rs`
- Roadmaps: `tasks/ROADMAP.md`, `tasks/MSH_ROADMAP.md`
- Archive: `tasks/archive/msh-completed-2026-01-31.md`

