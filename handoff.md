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

## How to use (msh)
- `msh sandbox list [--app NAME] [--json]`
- `msh sandbox logs ID [--timestamps] [--follow]`
- `msh sandbox wait ID [--timeout SECS]`

## Behavior notes
- `msh sandbox logs` requests `FileDescriptor::Unspecified` and filters to stdout/stderr; INFO logs are skipped.
- `msh sandbox wait` maps `GenericStatusTimeout` and `GenericStatusIdleTimeout` to `Error::SandboxTimeout`.
- When `wait` returns a non-zero exit code, msh exits with that code.

## Remaining work (next priorities)
1) Volume rm
   - Implement SDK file removal wrappers (`VOL-EXTRA-002`) in `crates/modal-rs/src/volume.rs`.
   - Wire `msh volume rm` in `msh/src/commands/volume.rs`.
2) Dicts + Queues
   - Implement SDK services (`DCT-001/002`, `QUE-001/002`) in new `dict.rs`/`queue.rs` and wire client exports.
   - Implement `msh dict *` and `msh queue *` in `msh/src/commands/`.
3) TUI data wiring
   - Sandboxes list + logs screens need live data (`msh/src/tui/`).

## Where to look first
- SDK: `crates/modal-rs/src/sandbox.rs`
- CLI: `msh/src/commands/sandbox.rs`
- Roadmaps: `tasks/ROADMAP.md`, `tasks/MSH_ROADMAP.md`
- Archive: `tasks/archive/msh-completed-2026-01-31.md`

