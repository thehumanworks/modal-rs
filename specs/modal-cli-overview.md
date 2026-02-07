# Modal CLI Parity — Overview

## Scope

Define the top-level CLI surface and shared behaviors required to match the current Python `modal` CLI, as observed via `modal --help` and Modal docs. This spec sets the global structure that all command groups must follow.

## Top-Level Command Set (Parity Target)

Commands must exist with the same names and help-grouping:

- Core runtime: `deploy`, `serve`, `shell`, `launch`, `run`
- Onboarding: `setup`
- Deployments: `app`, `container`
- Storage: `dict`, `nfs`, `secret`, `queue`, `volume`
- Configuration: `config`, `environment`, `profile`, `token`

## Shared Behaviors

### Environment Resolution (`--env`)

- Most commands accept `--env/-e` to select an Environment.
- If `--env` is omitted:
  - Use the default environment in the active profile.
  - Otherwise use `MODAL_ENVIRONMENT` if set.
  - Otherwise raise an error if the workspace has multiple environments.

### Output Formats

- `--json/--no-json` appears on list-like commands (apps, containers, dicts, queues, volumes, environments, profiles).
- When `--json` is set, output must be machine-readable JSON and omit extra formatting.

### Log Timestamps

- `--timestamps` appears where logs stream (`deploy`, `serve`, `run`, `app logs`, `container logs`).
- Format should match Python CLI output (timestamp prefix per line).

### Module vs File Reference (`-m`)

- Commands that accept a Python reference (deploy/serve/run/shell) accept `-m` to interpret input as a module path instead of a file path.

### Errors and Exit Codes

- Non-existent objects should map to a clear error message and non-zero exit code.
- Confirmation gates (`--yes`) must fail fast when required and not set for non-interactive use.
- When stdin is a TTY, destructive commands should prompt for confirmation and wait for input.

## Implementation Notes (modalrs)

- The `modalrs` binary should either:
  - Provide a `modal`-compatible subcommand layout, or
  - Provide a `modal` alias binary that forwards to `modalrs` (preferred for parity).
- The CLI structure should be implemented with a standard parser (e.g., `clap`) to mirror help output and flag semantics.

## SDK Dependencies

- Environment resolution must reuse config logic in `modal-rs` (or shared config module).
- JSON output should be structured, stable, and testable.

## Tests

- CLI help snapshot tests for each command group.
- JSON output schema tests for list commands.
- Environment selection tests covering default profile, `MODAL_ENVIRONMENT`, and explicit `--env`.
