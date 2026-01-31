# Modal CLI Parity — Configuration & Identity

## Scope

Parity for:
- `modal setup`
- `modal config {show,set-environment}`
- `modal environment {list,create,delete,update}`
- `modal profile {activate,current,list}`
- `modal token {set,new,info}`

## `modal setup`

**Usage**: `modal setup [OPTIONS]`
- Options: `--profile TEXT`.
- Behavior: bootstrap config file and token via browser/device flow.

## `modal config`

### `modal config show`

- Usage: `modal config show [OPTIONS]`
- Options: `--redact/--no-redact` (default redact).
- Behavior: print current profile config (redacted secrets by default).

### `modal config set-environment`

- Usage: `modal config set-environment ENVIRONMENT_NAME`
- Behavior: sets default environment used when `--env` is omitted.

## `modal environment`

- `modal environment list`
  - Options: `--json/--no-json`.

- `modal environment create NAME`
  - Create new environment; name is unique and case-sensitive.

- `modal environment delete NAME`
  - Options: `--yes/-y`.
  - Behavior: deletes environment and all apps within.

- `modal environment update CURRENT_NAME`
  - Options: `--set-name TEXT`, `--set-web-suffix TEXT`.

## `modal profile`

- `modal profile activate PROFILE`
- `modal profile current`
- `modal profile list` (options: `--json/--no-json`)

## `modal token`

### `modal token set`

- Options:
  - `--token-id TEXT`
  - `--token-secret TEXT`
  - `--profile TEXT`
  - `--activate/--no-activate` (default activate)
  - `--verify/--no-verify` (default verify)
- Behavior: prompt for credentials if missing.

### `modal token new`

- Options:
  - `--profile TEXT`
  - `--activate/--no-activate` (default activate)
  - `--verify/--no-verify` (default verify)
  - `--source TEXT`
- Behavior: uses authenticated web session to create new token.

### `modal token info`

- Displays current token metadata.

## Environment Semantics (Docs)

- Environments partition workspaces; each has its own secrets and object namespace.
- CLI must support up to large environment counts and web suffix configuration.

## SDK Dependencies (modal-rs)

- Profile/config storage and edits.
- Environment CRUD endpoints.
- Token validation and metadata fetch.

## Tests

- Config read/write unit tests (redaction, default env).
- CLI parsing tests for all subcommands.
