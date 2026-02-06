# CLI Reference

## Synopsis

```
asi [OPTIONS]
```

## Options

| Flag | Type | Default | Description |
|------|------|---------|-------------|
| `--codex <N>` | `usize` | `0` | Number of Codex sandboxes to create. |
| `--claude <N>` | `usize` | `0` | Number of Claude Code sandboxes to create. |
| `--source <STRATEGY>` | enum | `git-clone` | Source strategy: `git-clone`, `upload-cwd`, or `none`. |
| `--no-local-changes` | flag | `false` | Exclude uncommitted/unpushed changes when using `git-clone`. |
| `--image <ID>` | `String` | _(none)_ | Override image ID for all sandboxes. Bypasses Dict lookup. |
| `--config <PATH>` | `PathBuf` | `.agents/asi/config.toml` | Path to the config file. |
| `--port <PORT>` | `u32` | _(none)_ | Additional encrypted port (repeatable). |
| `--port-plain <PORT>` | `u32` | _(none)_ | Additional unencrypted port (repeatable). |
| `--env <KEY=VALUE>` | `String` | _(none)_ | Additional environment variable (repeatable). |
| `--secret <NAME>` | `String` | _(none)_ | Additional Modal secret by name (repeatable). |
| `-h, --help` | | | Print help. |

## Merge Precedence

CLI flags take the highest precedence, then config file values, then hardcoded defaults:

```
CLI flag  >  config file  >  hardcoded default
```

For example, `--codex 3` overrides `[sandbox.agents.codex] count = 2` from the config file.

The `--no-local-changes` flag is a one-way override: when present it forces
`include_local_changes = false` regardless of the config file value.

### Additive flags (`--port`, `--port-plain`, `--env`, `--secret`)

These flags are **additive** to per-agent hardcoded defaults and config file values:

- **Ports**: CLI ports + config ports + agent default ports are merged and deduplicated.
- **Env vars**: CLI env + config env are merged (CLI wins over config on conflict). Agent
  hardcoded defaults always win over both (e.g., Claude's `IS_SANDBOX=1` cannot be overridden).
- **Secrets**: CLI secrets + config secrets + agent default secrets are combined (deduplicated).

## Output Behavior

- **stdout**: Sandbox IDs, one per line. Printed immediately after sandbox creation, before
  background setup completes. Safe for piping to other tools.
- **stderr**: Status messages, warnings, and errors. Includes progress from background setup
  and a final "All sandboxes ready." or error summary.

## Exit Codes

- `0` -- all sandboxes created and set up successfully.
- `1` -- fatal error (connection failure, image not found, config parse error, etc.).

If background setup fails for some sandboxes but creation succeeded, the IDs are still printed
to stdout and errors are reported on stderr. The process exits with code `1`.

## Examples

```bash
# Minimal: one codex sandbox with all defaults
asi --codex 1

# Override image for all sandboxes
asi --codex 2 --claude 2 --image im-abc123

# Use a custom config path
asi --config ~/projects/myapp/.agents/asi/config.toml

# Clone remote repo without local patches
asi --codex 3 --source git-clone --no-local-changes

# Upload CWD (non-git directory or when you want exact file copies)
asi --claude 1 --source upload-cwd

# No code delivery -- just get empty sandboxes
asi --codex 1 --claude 1 --source none

# Add extra encrypted ports (merged with agent defaults, deduplicated)
asi create --codex 1 --port 9090 --port 9091

# Add extra unencrypted ports
asi create --claude 1 --port-plain 8443

# Set extra environment variables (agent defaults win on conflict)
asi create --codex 1 --env MY_VAR=value --env DEBUG=1

# Attach extra Modal secrets by name
asi create --claude 1 --secret my-secret --secret another-secret

# Combine extras
asi create --codex 2 --port 9090 --env FOO=bar --secret my-secret
```
