# Modal CLI Parity — Storage

## Scope

Parity for:
- `modal dict`
- `modal queue`
- `modal secret`
- `modal volume`
- `modal nfs`

## `modal dict`

### Commands

- `modal dict create NAME`
  - Options: `--env/-e`.
  - Behavior: create if missing (no-op if exists).

- `modal dict list`
  - Options: `--env/-e`, `--json/--no-json`.

- `modal dict clear NAME`
  - Options: `--yes/-y`, `--env/-e`.

- `modal dict delete NAME`
  - Options: `--allow-missing`, `--yes/-y`, `--env/-e`.

- `modal dict get NAME KEY`
  - Options: `--env/-e`.
  - Behavior: keys treated as strings in CLI.

- `modal dict items NAME [N]`
  - Options: `--all/-a`, `--repr/-r`, `--json/--no-json`, `--env/-e`.
  - Defaults: `N=20` when omitted.

### Semantics (Docs)

- Dict items are cloud-backed, serialized via `cloudpickle`.
- Objects expire after 7 days of inactivity; object size limit 100 MiB.

## `modal queue`

### Commands

- `modal queue create NAME`
  - Options: `--env/-e`.
  - Behavior: no-op if exists.

- `modal queue delete NAME`
  - Options: `--allow-missing`, `--yes/-y`, `--env/-e`.

- `modal queue list`
  - Options: `--env/-e`, `--json/--no-json`.

- `modal queue clear NAME`
  - Options: `--partition/-p`, `--all/-a`, `--yes/-y`, `--env/-e`.

- `modal queue peek NAME [N]`
  - Options: `--partition/-p`, `--env/-e`.
  - Defaults: `N=1`.

- `modal queue len NAME`
  - Options: `--partition/-p`, `--total/-t`, `--env/-e`.

### Semantics (Docs)

- Queues are partitioned FIFO with string keys.
- 1 MiB max item size; 5,000 items per partition.

## `modal secret`

### Commands

- `modal secret list`
  - Options: `--env/-e`, `--json/--no-json`.

- `modal secret create SECRET_NAME [KEY=VALUE ...]`
  - Options: `--env/-e`, `--from-dotenv PATH`, `--from-json PATH`, `--force`.

- `modal secret delete NAME`
  - Options: `--allow-missing`, `--yes/-y`, `--env/-e`.

### Semantics (Docs)

- Secrets are mounted into container env vars.
- CLI supports creation from explicit key-values, dotenv, or JSON.

## `modal volume`

### Management

- `modal volume create NAME`
  - Options: `--env/-e`, `--version INTEGER` (VolumeFS version).

- `modal volume list`
  - Options: `--env/-e`, `--json/--no-json`.

- `modal volume delete NAME`
  - Options: `--allow-missing`, `--yes/-y`, `--env/-e`.

- `modal volume rename OLD_NAME NEW_NAME`
  - Options: `--yes/-y`, `--env/-e`.

### File Operations

- `modal volume get VOLUME_NAME REMOTE_PATH [LOCAL_DESTINATION]`
  - Options: `--force/--no-force`, `--env/-e`.
  - `LOCAL_DESTINATION = -` streams to stdout.

- `modal volume ls VOLUME_NAME [PATH]`
  - Options: `--env/-e`, `--json/--no-json`.
  - Default `PATH=/`.

- `modal volume put VOLUME_NAME LOCAL_PATH [REMOTE_PATH]`
  - Options: `--force/-f`, `--env/-e`.
  - If `REMOTE_PATH` ends with `/`, treat as directory.

- `modal volume rm VOLUME_NAME REMOTE_PATH`
  - Options: `--recursive/-r`, `--env/-e`.

- `modal volume cp VOLUME_NAME PATHS...`
  - Options: `--recursive/-r`, `--env/-e`.

### Semantics (Docs)

- Volumes require explicit `commit()`/`reload()` semantics in code.
- Volume v2 has different limits; CLI must honor `--version` for create.

## `modal nfs`

### Management

- `modal nfs list`
  - Options: `--env/-e`, `--json/--no-json`.

- `modal nfs create NAME`
  - Options: `--env/-e`.

- `modal nfs delete NFS_NAME`
  - Options: `--yes/-y`, `--env/-e`.

### File Operations

- `modal nfs ls VOLUME_NAME [PATH]`
  - Options: `--env/-e`.
  - Default `PATH=/`.

- `modal nfs put VOLUME_NAME LOCAL_PATH [REMOTE_PATH]`
  - Options: `--env/-e`.

- `modal nfs get VOLUME_NAME REMOTE_PATH [LOCAL_DESTINATION]`
  - Options: `--force/--no-force`, `--env/-e`.
  - Supports globbing on `REMOTE_PATH`.

- `modal nfs rm VOLUME_NAME REMOTE_PATH`
  - Options: `--recursive/-r`, `--env/-e`.

## SDK Dependencies (modal-rs)

- Dict/Queue services (list, get/peek, items, clear, delete).
- Secret service (list/create/delete).
- Volume and NFS file APIs (list/get/put/rm/cp), v2 support.

## Tests

- CLI parsing for each subcommand/option.
- JSON output tests for list commands.
- File transfer tests behind `ignored` (requires credentials).
