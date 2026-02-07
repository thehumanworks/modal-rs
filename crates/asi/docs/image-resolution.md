# Image Resolution

Each sandbox needs a container image. ASI resolves the image through a three-tier chain.

## Resolution Chain

```
CLI --image flag  >  config image_id  >  Modal Dict lookup
```

### 1. CLI `--image <ID>`

Highest precedence. When provided, all sandboxes (both Codex and Claude Code) use this image
directly via `client.images().from_id(id)`. No Dict lookup occurs.

### 2. Config `image_id`

If `--image` is not passed on the command line, the `image_id` field from
`[sandbox]` in the config file is used. Same behavior as the CLI flag -- applies
to all sandboxes uniformly.

### 3. Modal Dict Lookup (per-agent)

When neither the CLI flag nor the config file specifies an image ID, each agent type resolves
its own image from a Modal Dict named `"image-config"` in the app's environment.

The lookup keys are:

| Agent | Dict Key | Description |
|-------|----------|-------------|
| Codex | `codex` | Image ID for Codex sandboxes |
| Claude Code | `claude_code` | Image ID for Claude Code sandboxes |

This allows different agent types to use different images without any CLI/config changes. The
Dict values are stored as strings (e.g., `im-abc123...`) and fetched via typed
`dict.get::<String>(key)`.

### Error Behavior

- If the Dict `"image-config"` does not exist, sandbox creation fails with an error.
- If the Dict exists but the expected key is missing, sandbox creation fails with:
  `"Image config for codex not found"` or `"Image config for claude code not found"`.
- If the image ID (from any source) does not resolve to a valid image, the Modal API returns an
  error.

## Setting Up the Dict

Use the `modalrs` CLI or the Modal dashboard to populate the `image-config` Dict:

```bash
# Set the codex image
modalrs dict put image-config codex "im-xxxYourCodexImageId"

# Set the claude code image
modalrs dict put image-config claude_code "im-xxxYourClaudeImageId"
```

This setup is a one-time operation per environment. Update the Dict values when you build new
images.
