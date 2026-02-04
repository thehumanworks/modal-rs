# modalpy AGI Codex CLI

A fast, free‑threaded Python 3.14t CLI for creating and managing Modal sandboxes with Codex preinstalled.

## Requirements

- Python 3.14 **free‑threading build** (3.14t)
- `PYTHON_GIL=0` for maximum throughput
- Modal credentials configured (`modal` CLI or `~/.modal.toml`)
- Optional: `GITHUB_TOKEN` and `~/.codex/auth.json` for Codex + GitHub tooling

## Install

```bash
uv sync
```

Or editable install:

```bash
pip install -e .
```

## Usage

Run with free‑threading enabled:

```bash
PYTHON_GIL=0 agi codex up -n 1
```

### Create sandboxes

```bash
agi codex up -n 3 --name my-codex
```

- Copies `cwd` to `/workdir` (respects `.gitignore` but includes `.git`)
- Git is configured in the sandbox from your local `git config --global` values
- A name prefix creates a stored alias: `my-codex-<sandbox_id>`

### Exec Codex

```bash
agi codex exec --sandbox-id sb-xxx --prompt "Summarize this repo" --model gpt-5.2 --reasoning-effort low
```

Resume options:

- Default: `--resume last`
- New session: `--no-resume`

### Terminate

```bash
agi codex down sb-xxx
agi codex down --all
```

### Pull files

```bash
agi codex pull sb-xxx --path /workdir
agi codex pull --all --path /workdir
```

### Copy local → sandbox

```bash
agi codex cp sb-xxx --local-path ./src --remote-path /workdir/src
```

### SSH tunnel info

```bash
agi codex tunnel sb-xxx
```

Copies your `~/.ssh/id_ed25519.pub` (and any additional `--pubkey-path`) into the sandbox and prints the SSH command.

## Sandbox name aliases

When you supply `--name`, the CLI registers a local alias in:

- `~/.modalpy/sandboxes.json`

You can use `--sandbox-name` instead of `--sandbox-id` for subsequent commands.
