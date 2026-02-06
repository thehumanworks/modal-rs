# Sandbox Agents

ASI supports two agent types, each with its own sandbox setup logic. Both share the same
base infrastructure (volumes, ports, timeouts, source strategy) but differ in secrets and
post-creation hooks.

## Common Setup

Both agent types receive:

- **Workdir volume**: an ephemeral V2 volume named `asi-{agent}-{cwd_name}-{uuid}`, mounted
  at the configured `workdir` (default `/workdir`). Each sandbox gets its own volume.
- **Ports**: SSH (port 22, unencrypted) and web (3000, 4093, 5173, 8000, 8080, 8081, encrypted).
- **Timeouts**: configurable via `timeout` / `idle_timeout` (default 86400s / 24h each).
- **Working directory**: set to the configured `workdir`.

After creation, the source strategy runs in the background (git clone, CWD upload, or none).

## Codex (`SandboxKind::Codex`)

### Image

Resolved from the `"image-config"` Dict with key `"codex"`, unless overridden by `--image` or
`image_id` in the config. See [Image Resolution](image-resolution.md).

### Post-creation hook: `login_from_local_codex_auth`

After sandbox creation, ASI copies `~/.codex/auth.json` from the local machine into the
sandbox at `/root/.codex/auth.json`. This provides the Codex agent with authentication
credentials without requiring a Modal secret.

If `~/.codex/auth.json` does not exist locally, the Codex sandbox creation fails.

### Secrets

None injected by default. Authentication is handled via the file copy above.

## Claude Code (`SandboxKind::ClaudeCode`)

### Image

Resolved from the `"image-config"` Dict with key `"claude_code"`, unless overridden by
`--image` or `image_id` in the config. See [Image Resolution](image-resolution.md).

### Secrets

A Modal secret named `"claude-code"` is fetched from the app environment. It must contain:

- `CLAUDE_CODE_OAUTH_TOKEN` -- the OAuth token for Claude Code authentication.

This secret is injected into the sandbox at creation time via `SandboxOptions::with_secrets`.

### Post-creation hook

None. Claude Code authenticates via the injected environment variable.

## Adding New Agent Types

To add a new agent type:

1. Add a variant to `SandboxKind` enum.
2. Create a `create_<agent>_sandbox` async function following the pattern of the existing ones.
3. Add a `[sandbox.agents.<agent>]` section to the config structs and `AgentsConfig`.
4. Add a `--<agent> <N>` CLI flag.
5. Wire it into `create_sandbox` match and the batch builder in `main()`.
6. Add the agent's Dict key to the `"image-config"` Dict.
