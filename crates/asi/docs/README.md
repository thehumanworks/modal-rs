# ASI Documentation

ASI provisions Modal sandboxes for AI coding agents (Codex, Claude Code). It handles sandbox
creation, image resolution, code delivery, and agent-specific authentication -- all from a
single CLI binary backed by an optional project-level config file.

## Table of Contents

- [CLI Reference](cli.md) -- flags, usage examples, and exit behavior.
- [Configuration](config.md) -- `.agents/asi/config.toml` format, field reference, and merge
  precedence (CLI > config > defaults).
- [Source Strategies](source-strategies.md) -- how code reaches the sandbox: git clone + patch,
  CWD upload, or none.
- [Image Resolution](image-resolution.md) -- the chain used to determine which container image
  each sandbox runs: CLI flag, config file, Modal Dict lookup.
- [Sandbox Agents](sandbox-agents.md) -- per-agent sandbox setup for Codex and Claude Code,
  including secrets, volumes, ports, and post-creation hooks.

## Quick Start

```bash
# Provision 2 Codex + 2 Claude Code sandboxes using defaults
asi create --codex 2 --claude 2

# Clone remote only (exclude local uncommitted/unpushed changes)
asi create --codex 1 --source git-clone --no-local-changes

# Upload CWD instead of cloning
asi create --claude 1 --source upload-cwd

# Skip code delivery entirely
asi create --codex 1 --source none

# Use a project config file
asi create --config .agents/asi/config.toml

# Execute a command in a running sandbox (by ID)
asi exec sb-abc123 -- bash -c "echo hello"

# Execute a command in a running sandbox (by name)
asi exec --name asi-my-app-codex-0 --app asi -- make test
```

Sandbox IDs are printed to stdout (one per line) for machine consumption. A rich summary
table is printed to stderr after creation with the following columns:

```
PROJECT    AGENT    NAME                      SANDBOX ID       VOLUME                                    EXPIRES
my-app     codex    asi-my-app-codex-0        sb-abc123def     asi-codex-my-app-<uuid>                   2026-02-07 13:05 PST
my-app     claude   asi-my-app-claude-0       sb-xyz789ghi     asi-claude-my-app-<uuid>                  2026-02-07 13:05 PST
```

Sandbox naming is project-aware: names follow the pattern `asi-{project}-{agent}-{index}`,
where `{project}` is the lowercased, sanitized last component of the current directory.
Indexing is conflict-free -- before creation, existing active sandboxes are queried to
determine the next available index for each agent type.

Background setup (code delivery) runs concurrently and reports status to stderr when complete.

## Code Layout

```
crates/asi/src/
  lib.rs      -- pub mod declarations
  main.rs     -- CLI parse + subcommand dispatch (create / exec)
  cli.rs      -- Cli, Command enum (Create/Exec), CreateArgs, ExecArgs, SourceStrategy
  config.rs   -- AsiConfig, load_config(), ResolvedConfig
  exec.rs     -- run_exec(), resolve_sandbox(), validate_args()
  git.rs      -- LocalRepoState, detect_repo_state()
  sandbox.rs  -- SandboxKind, create_*_sandbox, create_many_sandboxes
  source.rs   -- git clone/patch, CWD upload, filesystem helpers
```
