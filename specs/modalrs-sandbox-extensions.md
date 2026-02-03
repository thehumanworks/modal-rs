# modalrs Sandbox Extensions (Beyond Python CLI Parity)

## Scope

Extend the Rust CLI (`modalrs`) to provide sandbox management that is not available in the Python `modal` CLI while still preserving parity with existing `modal` commands.

## Current State (as of 2026-01-30)

- `modalrs create <SANDBOX_NAME> <VOLUME_NAME>`: creates app, volume, uploads CWD, spawns sandbox.
- `modalrs terminate <SANDBOX_ID>`: terminates sandbox by id.

## Goals

1. **Full sandbox lifecycle management**: create, list, inspect, exec, logs, terminate.
2. **Volume workflows**: create/mount volumes on demand, batch upload CWD in parallel, and sync results back.
3. **Parallel sandbox orchestration**: spawn N sandboxes concurrently with controlled concurrency.
4. **Parity-friendly UX**: align behavior and flags with `modal shell` where possible.

## Proposed CLI Surface

### `modalrs sandbox create`

**Usage**: `modalrs sandbox create [OPTIONS] NAME`

**Options**
- `--app TEXT` (default: `boxed`)
- `--env TEXT` (default: `main`)
- `--image TEXT` (image id or tag)
- `--workdir TEXT` (default: `/workdir`)
- `--volume NAME[:MOUNT]` (repeatable)
- `--secret NAME` (repeatable)
- `--cpu INTEGER`, `--memory INTEGER`, `--gpu TEXT`
- `--timeout SECONDS`, `--idle-timeout SECONDS`
- `--cloud TEXT`, `--region TEXT`
- `--name TEXT` (explicit sandbox name, if different from positional)
- `--tag KEY=VALUE` (repeatable)
- `--count INTEGER` (spawn multiple sandboxes)
- `--concurrency INTEGER` (limit parallel creates)

**Behavior**
- When `--count` > 1, create sandboxes concurrently with a semaphore cap (`--concurrency`).
- Print sandbox ids as they are created (newline-delimited; `--json` optional future).

### `modalrs sandbox list`

**Usage**: `modalrs sandbox list [OPTIONS]`

**Options**
- `--env TEXT`
- `--app TEXT`
- `--name TEXT`
- `--tag KEY=VALUE` (repeatable)
- `--json`

**Behavior**
- List active sandboxes. Support filtering by name/tag/app.

### `modalrs sandbox exec`

**Usage**: `modalrs sandbox exec [OPTIONS] SANDBOX_ID -- COMMAND...`

**Options**
- `--pty/--no-pty`
- `--timeout SECONDS`
- `--stdout {pipe,stdout,devnull}`
- `--stderr {pipe,stdout,devnull}`

**Behavior**
- Execute command via sandbox exec API; supports streaming output.

### `modalrs sandbox logs`

**Usage**: `modalrs sandbox logs [OPTIONS] SANDBOX_ID`

**Options**
- `--timestamps`
- `--follow/--no-follow` (default follow)

**Behavior**
- Stream logs (stdout/stderr) from sandbox processes.

### `modalrs sandbox terminate`

**Usage**: `modalrs sandbox terminate [OPTIONS] SANDBOX_ID...`

**Options**
- `--yes/-y`
- `--concurrency INTEGER`

**Behavior**
- Terminate multiple sandboxes in parallel.

## Volume/CWD Sync Extensions

### `modalrs volume sync`

**Usage**: `modalrs volume sync [OPTIONS] VOLUME_NAME [PATH]`

**Options**
- `--env TEXT`
- `--exclude GLOB` (repeatable)
- `--concurrency INTEGER`
- `--dry-run`
- `--direction {push,pull}` (default push)

**Behavior**
- Push: upload CWD (or PATH) to volume, skip default excludes (`target`) and honor `.gitignore`/global gitignore rules.
- Pull: download volume to local path (optional future).

## SDK Dependencies (modal-rs)

- `SandboxService::list`, `SandboxService::exec`, `SandboxService::logs` (missing today).
- Streaming abstractions for stdout/stderr.
- Tagging and filtering support in sandbox list API.
- Concurrency-friendly volume upload APIs.

## Tests

- Unit tests for CLI parsing and concurrency limiting.
- Integration tests behind `ignored` for sandbox create/exec/terminate.

## Open Questions

- Canonical log streaming API for sandboxes (control-plane vs task command router).
- Sandbox list filters and tags support in the Rust SDK.
