# Configuration

ASI reads an optional TOML config file from `.agents/asi/config.toml` (relative to CWD) by
default, or from the path specified by `--config`. If the file does not exist, all values fall
back to their hardcoded defaults. A parse error in an existing file is fatal.

## Full Example

```toml
[sandbox]
image_id = "im-eIJSk0lJj0HdrByLQOU2Jc"
app_name = "asi"
environment = "main"
workdir = "/workdir"
timeout = 86400
idle_timeout = 86400

# Source strategy: "git-clone" | "upload-cwd" | "none"
source = "git-clone"

# When source = "git-clone":
include_local_changes = true

# Additional ports, env vars, and secrets (additive to per-agent defaults)
encrypted_ports = [9090, 9091]
unencrypted_ports = [8443]
env = { MY_VAR = "value", DEBUG = "1" }
secrets = ["my-secret", "another-secret"]

[sandbox.agents.codex]
count = 2

[sandbox.agents.claude]
count = 2
```

## Field Reference

### `[sandbox]`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `image_id` | `String` | _(none)_ | Modal image ID. When set, all sandboxes use this image directly (bypasses Dict lookup). |
| `app_name` | `String` | `"asi"` | Modal app name for sandbox creation. |
| `environment` | `String` | `"main"` | Modal environment name. |
| `workdir` | `String` | `"/workdir"` | Working directory inside the sandbox. Also used as the volume mount point. |
| `timeout` | `u32` | `86400` | Sandbox timeout in seconds. |
| `idle_timeout` | `u32` | `86400` | Sandbox idle timeout in seconds. |
| `source` | `String` | `"git-clone"` | Source strategy. One of: `git-clone`, `upload-cwd`, `none`. See [Source Strategies](source-strategies.md). |
| `include_local_changes` | `bool` | `true` | When `source = "git-clone"`, whether to capture and apply uncommitted changes and unpushed commits. |
| `encrypted_ports` | `Vec<u32>` | `[]` | Additional encrypted ports to open, merged with per-agent defaults. |
| `unencrypted_ports` | `Vec<u32>` | `[]` | Additional unencrypted ports to open, merged with per-agent defaults. |
| `env` | `Map<String, String>` | `{}` | Additional environment variables, merged with per-agent defaults (agent defaults win on conflict). |
| `secrets` | `Vec<String>` | `[]` | Additional Modal secrets by name, appended to per-agent defaults. |

### `[sandbox.agents.codex]`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `count` | `usize` | `0` | Number of Codex sandboxes to create. |

### `[sandbox.agents.claude]`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `count` | `usize` | `0` | Number of Claude Code sandboxes to create. |

## Merge Precedence

All fields follow CLI > config > hardcoded default precedence. See the
[CLI Reference](cli.md#merge-precedence) for details.

## File Location

The config file is resolved relative to the current working directory. The intended convention
is to commit `.agents/asi/config.toml` to your project repository so that sandbox provisioning
is reproducible per-project.
