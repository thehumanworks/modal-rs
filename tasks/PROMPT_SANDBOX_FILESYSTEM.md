# Handoff Prompt: modalrs Sandbox File Transfer (No Volume Required)

You are Codex in “code mode” with terminal access in the repo at:
`/Users/mish/workspaces/experiments/modal-rs`

## Goal

Implement **sandbox filesystem transfers** for `modalrs` (CLI) backed by Modal’s sandbox filesystem RPCs, so users can:
- upload/copy files and directories local -> sandbox (with overwrite)
- download files and directories sandbox -> local (with overwrite)
- delete files/directories in the sandbox (recursive)

This must work **regardless of whether a Volume is attached**.

## Ground Truth (Read First)

1. Repo instructions: `AGENTS.md` (root) and `crates/modal-rs/AGENTS.md` (for SDK changes).
2. CLI spec for this feature: `specs/modalrs-sandbox-filesystem.md`.
3. Task tracking:
   - SDK parity: `tasks/ROADMAP.md` (see `SFS-001`)
   - CLI roadmap: `tasks/MODALRS_ROADMAP.md` (see `MODALRS-SDK-005` and `MODALRS-CLI-009`)
   - Automation queue: `specs/task-queue.md` (see `MODALRS-SANDBOX-FS`)
4. Proto definitions: `crates/modal-rs/src/api.proto`:
   - `SandboxGetTaskId`
   - `ContainerFilesystemExec` + `ContainerFilesystemExecGetOutput`
   - Requests: `ContainerFileOpenRequest`, `ContainerFileReadRequest`, `ContainerFileWriteRequest`,
     `ContainerFileFlushRequest`, `ContainerFileCloseRequest`, `ContainerFileSeekRequest`,
     `ContainerFileLsRequest`, `ContainerFileMkdirRequest`, `ContainerFileRmRequest`
   - Streaming output: `FilesystemRuntimeOutputBatch` (`output` chunks + optional `error` + `eof`)

## Implementation Plan (Do This, Don’t Just Describe)

### 1) Add SDK support in `crates/modal-rs`

Create `crates/modal-rs/src/sandbox_filesystem.rs` implementing a small, testable wrapper around the control-plane RPCs:
- Resolve `task_id` for a running sandbox via `SandboxGetTaskId(sandbox_id, wait_until_ready=true, timeout=55)`.
- Implement `run_filesystem_exec(...)`:
  - Call `ContainerFilesystemExec` to obtain `exec_id` (and `file_descriptor` for open).
  - Drain `ContainerFilesystemExecGetOutput(exec_id, timeout=55)` until `eof=true`.
  - If any streamed batch has `error`, map `SystemErrorCode` + message into a Rust error (include the code).
  - Retry output stream initialization for retryable gRPC errors (match Go/JS/Python: ~10 retries).
- Implement `SandboxFile` (fd-based):
  - `read(n: Option<u32>) -> Vec<u8>` (looped reads are handled by caller for large files)
  - `write(&[u8])`, `flush()`, `close()`, `seek(offset, whence)`
- Implement directory helpers needed by CLI:
  - `ls(path) -> Vec<String>`: parse JSON bytes `{\"paths\": [...]}`.
  - `mkdir(path, parents: bool)`
  - `rm(path, recursive: bool)`

Wire it into the public API:
- Re-export in `crates/modal-rs/src/lib.rs`.
- Add ergonomic methods on `Sandbox` (and/or `SandboxService`) so `modalrs` doesn’t touch `client.inner_mut()` directly.

Add offline unit tests:
- JSON parse for `ls` output.
- Path-join helper behavior for absolute vs relative `ls` entries (if you implement a helper).
- Error mapping from `SystemErrorCode` into your error type(s).

### 2) Add CLI commands in `modalrs`

Update `modalrs/src/commands/sandbox.rs` to add:
- `modalrs sandbox ls <SANDBOX_ID> <PATH>`
- `modalrs sandbox mkdir <SANDBOX_ID> <PATH> [--parents]`
- `modalrs sandbox rm <SANDBOX_ID> <PATH> [--recursive]`
- `modalrs sandbox put <SANDBOX_ID> <LOCAL_PATH> [REMOTE_PATH] [--force] [--concurrency N]`
- `modalrs sandbox get <SANDBOX_ID> <REMOTE_PATH> [LOCAL_DESTINATION] [--recursive] [--force]`
- Optional: `modalrs sandbox cp <SRC> <DST> ...` with `<SANDBOX_ID>:/abs/path` remote syntax.

Implement directory transfers per `specs/modalrs-sandbox-filesystem.md`:
- Upload:
  - Walk local directories and `mkdir --parents` remotely as needed.
  - For each file: open `"w"` and stream writes in ~16 MiB chunks; flush/close.
  - Enforce overwrite semantics with `--force`.
- Download:
  - Detect file vs dir by attempting `open("r")`; if the error is `ISDIR`, treat as dir (requires `--recursive`).
  - Recurse using `ls`, joining child paths safely.
  - Enforce overwrite semantics with `--force`.
  - Support `LOCAL_DESTINATION = -` (stdout) for file downloads only.

Add CLI parsing tests in `modalrs/src/cli_tests.rs` for new subcommands/flags.

Add an ignored integration test (credentialed) that:
- creates a sandbox
- uploads a temp directory tree
- downloads it back
- byte-compares contents
- terminates the sandbox

### 3) Verify Success Locally (Mandatory)

Run:
- `cargo fmt --all`
- `cargo clippy -p modal-rs -- -D warnings`
- `cargo test -p modal-rs`
- `cargo test -p modalrs`
- `cargo build -p modal-rs --release`

If any step fails, fix it before stopping.

### 4) Update Task Tracking (Mandatory)

- Update `tasks/ROADMAP.md` (`SFS-001`) and `tasks/MODALRS_ROADMAP.md` (`MODALRS-SDK-005`, `MODALRS-CLI-009`) with `[x]/[~]` and brief notes.
- Update `specs/task-queue.md` if you split the work into multiple queued tasks.

## Output Requirements

- Keep tests deterministic and offline by default; gate credentialed tests with `#[ignore]` or a feature.
- Do not commit secrets.
- Prefer clean, reusable SDK APIs; keep CLI code thin.
- Report success with concrete evidence (tests/commands you ran and what passed).

