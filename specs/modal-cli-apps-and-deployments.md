# Modal CLI Parity — Apps & Deployments

## Scope

Parity for:
- `modal deploy`
- `modal serve`
- `modal run`
- `modal app {list,logs,rollback,stop,history}`

## `modal deploy`

**Usage**: `modal deploy [OPTIONS] APP_REF`

**Args**
- `APP_REF` (required): path to Python file, or module path with `-m`.

**Options**
- `--name TEXT`: deployment name override.
- `--env/-e TEXT`: target environment.
- `--stream-logs/--no-stream-logs`: stream logs upon deployment (default: no-stream-logs).
- `--tag TEXT`: version tag for deployment.
- `-m`: interpret `APP_REF` as module path.
- `--timestamps`: prefix logs with timestamps.

**Behavior**
- Builds image(s), creates objects, and deploys app.
- Re-deploy creates a new version; old version drains while new warms up.
- Rollbacks are exposed via `modal app rollback`.

## `modal serve`

**Usage**: `modal serve [OPTIONS] APP_REF`

**Options**
- `--timeout FLOAT`: server timeout for dev serve.
- `--env/-e TEXT`: target environment.
- `-m`: interpret `APP_REF` as module path.
- `--timestamps`: prefix logs with timestamps.

**Behavior**
- Hot-reloads code for web endpoints.
- Dev URLs include a `-dev` suffix (configurable by `MODAL_DEV_SUFFIX` or `.modal.toml`).

## `modal run`

**Usage**: `modal run [OPTIONS] FUNC_REF`

**Args**
- `FUNC_REF` (required): `{file|module}::{function}` or `{file|module}::{app}.{function}`.
- If app or function omitted and only one exists, infer automatically.

**Options**
- `-w/--write-result TEXT`: write return value to file.
- `-q/--quiet`: suppress progress indicators.
- `-d/--detach`: keep app running if local process disconnects.
- `-i/--interactive`: run app in interactive mode.
- `--env/-e TEXT`: target environment.
- `-m`: interpret as module path.
- `--timestamps`: prefix logs with timestamps.

**Behavior**
- Supports local entrypoints and remote functions.
- Entry points parse CLI args from `@app.local_entrypoint()`.

## `modal app`

### `modal app list`

- **Usage**: `modal app list [OPTIONS]`
- **Options**: `--env/-e`, `--json/--no-json`.
- **Behavior**: list deployed/running or recently stopped apps.

### `modal app logs`

- **Usage**: `modal app logs [OPTIONS] [APP_IDENTIFIER]`
- **Args**: app name or `ap-` id.
- **Options**: `--env/-e`, `--timestamps`.
- **Behavior**: stream logs while app active.

### `modal app rollback`

- **Usage**: `modal app rollback [OPTIONS] [APP_IDENTIFIER] [VERSION]`
- **Args**: app name/id; optional version (e.g., `v3`).
- **Options**: `--env/-e`.
- **Behavior**: redeploy previous version; requires app in deployed state. Team/Enterprise only.

### `modal app stop`

- **Usage**: `modal app stop [OPTIONS] [APP_IDENTIFIER]`
- **Options**: `--env/-e`.
- **Behavior**: stop deployment; requires redeploy to restart.

### `modal app history`

- **Usage**: `modal app history [OPTIONS] [APP_IDENTIFIER]`
- **Options**: `--env/-e`, `--json/--no-json`.
- **Behavior**: list deployment versions for a deployed app.

## SDK Dependencies (modal-rs)

- App list, logs, history, rollback, stop endpoints.
- Deployment create/update, version tagging.
- Log streaming support for deploy/run/serve/app logs (likely via task command router or control-plane streams).

## Tests

- CLI parsing tests for each command/options set.
- Integration tests (ignored by default) for deploy/run/serve with real credentials.
- JSON output tests for `app list` and `app history`.
