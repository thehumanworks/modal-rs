# Specs Index

Purpose: capture the modal CLI parity requirements for the Rust CLI (`modalrs`), plus extra sandbox management features and the Codex automation loop.

## Files

- `specs/modal-cli-overview.md` — top-level command set, shared behavior, output formats.
- `specs/modal-cli-apps-and-deployments.md` — `deploy`, `serve`, `run`, and `app` lifecycle management.
- `specs/modal-cli-runtime-and-containers.md` — `shell`, `launch`, `container` commands.
- `specs/modal-cli-storage.md` — `dict`, `queue`, `secret`, `volume`, `nfs` commands.
- `specs/modal-cli-configuration.md` — `setup`, `config`, `environment`, `profile`, `token` commands.
- `specs/modalrs-sandbox-extensions.md` — sandbox management beyond Python CLI parity.
- `specs/modalrs-sandbox-filesystem.md` — copy/upload/download/delete files and directories in sandboxes without Volumes.
- `specs/modalrs-shell-pty-performance.md` — PTY input batching + performance tests for `modalrs shell`.
- `specs/codex-loop.md` — Codex headless loop spec for iterative task execution.
- `specs/task-queue.md` — initial task queue consumed by `codex-loop.sh`.

## Conventions

- Specs are written for implementation in `modalrs` but reference Modal Python CLI parity.
- Each spec contains: scope, CLI contract, behavior, SDK dependencies, and test guidance.
- All commands must respect `--env` semantics and Modal config resolution.
