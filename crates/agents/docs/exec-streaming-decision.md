# Exec/Streaming Abstraction Decision

## Decision

Keep stream-draining runtime behavior in `crates/agents/src/sandbox.rs`.

- `crates/agents/src/codex.rs` remains responsible for Codex-specific command construction.
- `crates/agents/src/sandbox.rs` owns generic exec-stream handling, including draining stdout/stderr and waiting for process exit.
- `crates/agents/src/main.rs` stays orchestration-focused.

## Rationale

The agent will support both a CLI and a server, and both execution modes (`exec` and `stream`) may be used interchangeably for:

- generic sandbox commands
- Codex commands

Putting stream-drain logic in the sandbox module avoids duplicating runtime behavior between CLI and server paths while keeping Codex-specific concerns separate.

## Consequences

- CLI can call `drain_exec_stream_to_stdio` to print output as it arrives.
- Server can call `drain_exec_stream_to_writers` with custom sinks (for example, SSE/WebSocket buffers) instead of stdio.
- Codex entrypoints can provide convenience wrappers (for example, `codex::stream_to_stdio` and `codex::exec_to_stdio`) that compose command construction with sandbox-level output handling.
- `main.rs` no longer contains low-level stream plumbing.
