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
asi --codex 2 --claude 2

# Clone remote only (exclude local uncommitted/unpushed changes)
asi --codex 1 --source git-clone --no-local-changes

# Upload CWD instead of cloning
asi --claude 1 --source upload-cwd

# Skip code delivery entirely
asi --codex 1 --source none

# Use a project config file
asi --config .agents/asi/config.toml
```

Sandbox IDs are printed to stdout immediately after creation. Background setup (code delivery)
runs concurrently and reports status to stderr when complete.

## Code Layout

```
crates/asi/src/
  lib.rs      -- pub mod declarations
  main.rs     -- CLI parse + orchestration
  cli.rs      -- Cli struct (clap), SourceStrategy enum
  config.rs   -- AsiConfig, load_config(), ResolvedConfig
  git.rs      -- LocalRepoState, detect_repo_state()
  sandbox.rs  -- SandboxKind, create_*_sandbox, create_many_sandboxes
  source.rs   -- git clone/patch, CWD upload, filesystem helpers
```
