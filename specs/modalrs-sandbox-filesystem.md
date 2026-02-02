# modalrs Sandbox Filesystem (No Volume Required)

## Scope

Add `modalrs` commands to copy/upload, download, and delete files and directories in a running Modal Sandbox **without** requiring an attached Volume.

Implementation uses the Sandbox filesystem RPCs:
- `SandboxGetTaskId` (to resolve `task_id` from `sandbox_id`)
- `ContainerFilesystemExec` + `ContainerFilesystemExecGetOutput` (task-scoped filesystem operations)

## Non-goals

- High-throughput / very large transfers (prefer Volumes / buckets for that).
- Sandbox-to-sandbox copy (can be added later; initial target is local <-> sandbox).

## CLI Contract

### `modalrs sandbox ls`

Usage: `modalrs sandbox ls <SANDBOX_ID> <PATH>`

Behavior:
- Lists the immediate children of `PATH` in the sandbox.
- Errors if `PATH` does not exist or is not a directory.

### `modalrs sandbox mkdir`

Usage: `modalrs sandbox mkdir <SANDBOX_ID> <PATH> [--parents]`

Behavior:
- Creates a directory at `PATH`.
- With `--parents`, creates parents as needed.

### `modalrs sandbox rm`

Usage: `modalrs sandbox rm <SANDBOX_ID> <PATH> [--recursive]`

Behavior:
- Removes a file.
- With `--recursive`, removes directories recursively.

### `modalrs sandbox put`

Usage: `modalrs sandbox put <SANDBOX_ID> <LOCAL_PATH> [REMOTE_PATH] [--force] [--concurrency N]`

Behavior:
- Uploads a file or directory from local into the sandbox filesystem.
- If `REMOTE_PATH` is omitted:
  - Files: default to `/<basename(LOCAL_PATH)>`.
  - Dirs: default to `/<basename(LOCAL_PATH)>/`.
- If `REMOTE_PATH` ends with `/`, treat it as a destination directory and append the local basename.
- If `LOCAL_PATH` is a directory, require recursive upload (always recursive).
- Without `--force`, if a destination file exists, error instead of overwriting.

### `modalrs sandbox get`

Usage: `modalrs sandbox get <SANDBOX_ID> <REMOTE_PATH> [LOCAL_DESTINATION] [--recursive] [--force]`

Behavior:
- Downloads a file or directory from the sandbox to local.
- If `LOCAL_DESTINATION` is omitted:
  - Files: write to `./<basename(REMOTE_PATH)>`.
  - Dirs: write to `./<basename(REMOTE_PATH)>/` (requires `--recursive`).
- `LOCAL_DESTINATION = -` streams to stdout (files only).
- Without `--recursive`, error if `REMOTE_PATH` is a directory.
- Without `--force`, if a destination file exists, error instead of overwriting.

### `modalrs sandbox cp` (Optional Convenience)

Usage: `modalrs sandbox cp <SRC> <DST> [--recursive] [--force] [--concurrency N]`

Path syntax:
- Local: any path not containing `:`
- Remote: `<SANDBOX_ID>:/absolute/posix/path`

Behavior:
- Local -> remote is equivalent to `sandbox put`.
- Remote -> local is equivalent to `sandbox get`.
- Remote -> remote is out of scope for the initial implementation.

## Implementation Notes (RPC + Encoding)

### Getting the task id

Use `SandboxGetTaskId(sandbox_id, wait_until_ready=true, timeout=55)` and error if:
- `task_id` is missing (sandbox not running)
- `task_result` is present (sandbox already finished)

### Filesystem exec flow

For each operation:
1. Call `ContainerFilesystemExec(ContainerFilesystemExecRequest { task_id, oneof: ... })` and capture `exec_id`.
2. Drain `ContainerFilesystemExecGetOutput(exec_id, timeout=55)` until `eof=true`.
3. Treat `FilesystemRuntimeOutputBatch.error` as the operation error (map `SystemErrorCode` + message).
4. Retry output-stream setup for retryable gRPC errors (Go/JS/Python retry ~10 times).

### `ls` output format

`ContainerFileLsRequest` returns JSON bytes:
`{\"paths\": [\"foo\", \"bar\", ...]}`

Implementations should accept entries that are:
- absolute paths (`/tmp/foo`)
- or names relative to the queried directory (`foo`)

### Directory recursion strategy

Download (sandbox -> local):
- Try `open(remote, \"r\")`.
- If error code is `ISDIR`, treat as a directory (requires `--recursive`) and call `ls(remote)` and recurse.
- For each entry from `ls`, build child path:
  - If entry starts with `/`, use it as-is.
  - Else join with the parent directory using POSIX rules.

Upload (local -> sandbox):
- Create destination directories with `mkdir(parents=true)` as needed.
- For each file, `open(remote, \"w\")`, then write in chunks (recommend 16 MiB), flush, close.

## SDK Dependencies (modal-rs)

Add a new module: `crates/modal-rs/src/sandbox_filesystem.rs` implementing:
- `run_filesystem_exec(...)` helper around `ContainerFilesystemExec` + `ContainerFilesystemExecGetOutput`
- `SandboxFile` (fd-based) with read/write/flush/close/seek
- Convenience methods: `ls`, `mkdir`, `rm`

Expose these via `Sandbox` and/or `SandboxService` so `modalrs` does not need to call `client.inner_mut()` directly.

## Tests

Offline (default):
- Unit tests for JSON parsing of `ls` output.
- Unit tests for path-join behavior (absolute vs relative entries).
- CLI parsing tests for new subcommands and flags (`modalrs/src/cli_tests.rs`).

Credentialed (ignored or feature-gated):
- Spawn a sandbox, upload a temp directory, verify files exist, download it back, byte-compare, then terminate.

