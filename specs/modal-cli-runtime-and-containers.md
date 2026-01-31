# Modal CLI Parity — Runtime, Shell, Containers

## Scope

Parity for:
- `modal shell`
- `modal launch {jupyter,vscode}`
- `modal container {list,logs,exec,stop}`

## `modal shell`

**Usage**: `modal shell [OPTIONS] [REF]`

**Args**
- `REF` (optional):
  - Running container id or Sandbox id (`sb-...`).
  - Python file path, optionally with function specifier `module.py::func`.
  - Class method specifier `module.py::Cls.method`.

**Options**
- `--cmd/-c TEXT`: command to run (default `/bin/bash`).
- `--env/-e TEXT`: environment.
- `--image TEXT`: container image tag (when not using REF).
- `--add-python TEXT`: add python version to image (when not using REF).
- `--volume TEXT`: mount named volume at `/mnt/{name}` (repeatable).
- `--add-local TEXT`: mount local path at `/mnt/{basename}` (repeatable).
- `--secret TEXT`: mount named secret (repeatable).
- `--cpu INTEGER`: cpu count (when not using REF).
- `--memory INTEGER`: memory MiB (when not using REF).
- `--gpu TEXT`: gpu request (e.g., `a10g`, `a100:4`).
- `--cloud TEXT`: `aws|gcp|oci|auto`.
- `--region TEXT`: region or comma-separated list.
- `--pty`: run command with PTY.
- `-m`: module path instead of file path.

**Behavior**
- If `REF` is a Sandbox/container id: attach to running instance.
- If `REF` is app/function: resolve image, mounts, volumes, secrets from function spec.

## `modal launch`

**Usage**: `modal launch [OPTIONS] COMMAND [ARGS]...`

Subcommands:

### `modal launch jupyter`

- Options:
  - `--cpu INTEGER` (default 8)
  - `--memory INTEGER` (default 32768)
  - `--gpu TEXT`
  - `--timeout INTEGER` (default 3600)
  - `--image TEXT` (default `ubuntu:22.04`)
  - `--add-python TEXT` (default `3.11`)
  - `--mount TEXT`
  - `--volume TEXT`
  - `--detach/--no-detach` (default no-detach)

### `modal launch vscode`

- Options:
  - `--cpu INTEGER` (default 8)
  - `--memory INTEGER` (default 32768)
  - `--gpu TEXT`
  - `--image TEXT` (default `debian:12`)
  - `--timeout INTEGER` (default 3600)
  - `--mount TEXT`
  - `--volume TEXT`
  - `--detach/--no-detach` (default no-detach)

**Behavior**
- Launches serverless dev environment and prints connection URL.
- `--detach` keeps instance running after CLI exits.

## `modal container`

### `modal container list`

- **Usage**: `modal container list [OPTIONS]`
- **Options**: `--env/-e`, `--json/--no-json`.
- **Behavior**: list currently running containers.

### `modal container logs`

- **Usage**: `modal container logs [OPTIONS] CONTAINER_ID`
- **Options**: `--timestamps`.
- **Behavior**: stream logs.

### `modal container exec`

- **Usage**: `modal container exec [OPTIONS] CONTAINER_ID COMMAND...`
- **Options**: `--pty/--no-pty`.
- **Behavior**: execute command; supports `--` to pass flags to command.

### `modal container stop`

- **Usage**: `modal container stop [OPTIONS] CONTAINER_ID`
- **Behavior**: stop container (sends SIGINT and reassigns inputs).

## SDK Dependencies (modal-rs)

- Sandbox/container attach APIs (resolve container/sandbox by id).
- Container listing, log streaming, exec, stop endpoints.
- Sandboxes: `exec` and log streaming support for `modal shell` attach path.

## Tests

- CLI parsing coverage for subcommands and flags.
- PTY behavior tests (local validation; integration behind `ignored`).
