# Sandbox Agents

ASI supports two agent types, each with its own sandbox setup logic. Both share the same
base infrastructure (volumes, ports, timeouts, source strategy) but differ in secrets and
post-creation hooks.

## Common Setup

Both agent types receive:

- **Name**: each sandbox is named `asi-{project}-{agent}-{index}` (e.g.,
  `asi-my-app-codex-0`, `asi-my-app-claude-1`). The project slug is derived from the
  lowercased, sanitized last component of CWD. Indexing is conflict-free: existing active
  sandboxes are queried before creation so new sandboxes start at `max_existing_index + 1`.
  Names are set via `SandboxOptions::with_name()` and can be used to look up sandboxes later
  with `sandboxes().from_name()`.
- **Workdir volume**: an ephemeral V2 volume named `asi-{agent}-{cwd_name}-{uuid}`, mounted
  at the configured `workdir` (default `/workdir`). Each sandbox gets its own volume.
- **Ports**: SSH (port 22, unencrypted) and web (3000, 4093, 5173, 8000, 8080, 8081, encrypted).
- **Timeouts**: configurable via `timeout` / `idle_timeout` (default 86400s / 24h each).
- **Working directory**: set to the configured `workdir`.
- **GitHub secret**: a Modal secret named `"github"` with key `GITHUB_TOKEN` is injected into
  all sandboxes at creation time. This makes `$GITHUB_TOKEN` available in the sandbox
  environment for git operations and any tools the agent runs.

After creation, the source strategy runs in the background (git clone, CWD upload, or none).

### Sandbox Naming Rules

Modal sandbox names must:
- Match `^[a-zA-Z0-9-_.]+$` (alphanumeric, dashes, periods, underscores only).
- Be at most 64 characters.
- Not look like an App ID (e.g., `ap-XXXXXXXXXXXXXXXXXXXX`).

## Codex (`SandboxKind::Codex`)

### Image

Resolved from the `"image-config"` Dict with key `"codex"`, unless overridden by `--image` or
`image_id` in the config. See [Image Resolution](image-resolution.md).

### Secrets

- `"github"` (`GITHUB_TOKEN`) -- injected at sandbox level (common to all agents).

### Post-creation hook: `login_from_local_codex_auth`

After sandbox creation, ASI copies `~/.codex/auth.json` from the local machine into the
sandbox at `/root/.codex/auth.json`. This provides the Codex agent with authentication
credentials without requiring a Modal secret.

If `~/.codex/auth.json` does not exist locally, the Codex sandbox creation fails.

## Claude Code (`SandboxKind::ClaudeCode`)

### Image

Resolved from the `"image-config"` Dict with key `"claude_code"`, unless overridden by
`--image` or `image_id` in the config. See [Image Resolution](image-resolution.md).

### Secrets

- `"github"` (`GITHUB_TOKEN`) -- injected at sandbox level (common to all agents).
- `"claude-code"` (`CLAUDE_CODE_OAUTH_TOKEN`) -- the OAuth token for Claude Code
  authentication.

### Environment variables

- `IS_SANDBOX=1` -- set via `SandboxOptions::with_env()` at creation time.

### Post-creation hook

None. Claude Code authenticates via the injected environment variable.

## Adding New Agent Types

To add a new agent type:

1. Add a variant to `SandboxKind` enum and a `label()` match arm in `sandbox.rs`.
2. Create a `create_<agent>_sandbox` async function following the pattern of the existing ones.
3. Add a `[sandbox.agents.<agent>]` section to the config structs and `AgentsConfig` in
   `config.rs`.
4. Add a `--<agent> <N>` CLI flag in `cli.rs`.
5. Wire it into `create_sandbox` match in `sandbox.rs` and the batch builder in `main.rs`.
6. Add the agent's Dict key to the `"image-config"` Dict.
