# Repository Guidelines

## Workspace layout

This repository is a Rust workspace focused on the `modal-rs` SDK crate.

- `Cargo.toml`: workspace manifest (`edition = "2024"`).
- `crates/modal-rs/`: main SDK crate.
- `tasks/`: parity roadmap and reference notes.
  - `tasks/ROADMAP.md` is the source of truth for SDK parity work.
  - `tasks/resources/` contains cross-SDK reference docs.
- `crates/modal-rs/adrs/`: architecture decision records.

## Build, test, lint

**Always use `--release` for all `cargo build` invocations unless the user explicitly says
otherwise.**

Common commands:

- `cargo build -p modal-rs --release`
- `cargo test -p modal-rs`
- `cargo fmt --all`
- `cargo clippy -p modal-rs -- -D warnings`

## Standard Agent Workflow

For each task, follow this sequence unless the request explicitly says otherwise:
1) Read the problem and inspect relevant files.
2) Plan the work and create clear subtasks.
3) Research/confirm behavior against docs or repo specs as needed.
4) Write tests and code (prefer tests first when feasible).
5) Run `cargo fmt --all`, `cargo clippy -p modal-rs -- -D warnings`, `cargo test -p modal-rs`, and `cargo build -p modal-rs --release`.
6) Update docs/roadmaps/AGENTS.md when behavior or expectations change.

## Worktrees

- When a task references a specific git worktree path, run all commands from that worktree root and confirm with `git status --porcelain`.
- Prefer absolute paths in `apply_patch` edits when multiple worktrees are present, to avoid accidentally editing a different checkout.

## Knowledge Capture

**At the end of every conversation turn where research was performed or meaningful learnings
occurred, evaluate whether new information should be persisted.** Check:

- Did we discover API constraints, validation rules, or undocumented behavior? -> Add to
  `## modal-rs notes` in this file.
- Did we add or change a module, struct, or public API? -> Update notes and relevant docs.
- Did we learn something about Modal's API behavior (naming rules, secret handling, etc.)?
  -> Add a concise note.

If none of the above apply, no update is needed. Prefer concise, factual bullet points over
verbose prose.

Note: protobuf compilation typically requires `protoc` available on `PATH`.

## Security & configuration

Do not commit secrets.

Modal auth is resolved from `~/.modal.toml` (or `MODAL_CONFIG_PATH`) with profile selection
and environment overrides:

- `MODAL_CONFIG_PATH` overrides the config file path.
- `MODAL_PROFILE` selects a profile; otherwise the first profile with `active = true` is used
  (fallback: the first profile in the file).
- Environment variable overrides (highest precedence):
  - `MODAL_SERVER_URL`
  - `MODAL_TOKEN_ID`
  - `MODAL_TOKEN_SECRET`
  - `MODAL_ENVIRONMENT`
  - `MODAL_IMAGE_BUILDER_VERSION`
  - `MODAL_LOGLEVEL`
  - `MODAL_TASK_COMMAND_ROUTER_INSECURE`

Example `~/.modal.toml`:

```toml
[default]
token_id = "…"
token_secret = "…"
active = true
```

## Testing guidance

- Prefer unit tests colocated with modules via `#[cfg(test)] mod tests { ... }`.
- Keep tests deterministic and offline when possible.
- If integration tests requiring real Modal credentials are added, gate them behind an `ignored`
  test or a feature flag.

## Protobuf & gRPC

- Protos live in `crates/modal-rs/src/*.proto`.
- `crates/modal-rs/build.rs` compiles protobuf into `OUT_DIR` at build time.
- Do not edit generated code; modify `.proto` files instead.

## Roadmap tracking

Update `tasks/ROADMAP.md` as features are implemented, including marking tasks as `[x]` / `[~]`
and adding follow-up tasks when necessary.

## modal-rs notes

- **Function invocation (`Function.remote` / `Function.spawn`)**
  - Use the libmodal-style invocation flow (`FunctionMap` with `FUNCTION_CALL_TYPE_UNARY`) rather than the legacy `FunctionAsyncInvoke` path.
  - **Input encoding:** prefer `DATA_FORMAT_CBOR` when advertised in `FunctionHandleMetadata.supported_input_formats`; fall back to `DATA_FORMAT_PICKLE` when CBOR isn't supported.
  - **Large payloads:** if the encoded `(args, kwargs)` exceeds the inline limit (`FunctionHandleMetadata.max_object_size_bytes` when set; otherwise 2MiB), upload via `BlobCreate` and pass `args_blob_id` instead of inline bytes.
  - **Output decoding:** decode based on `FunctionGetOutputsItem.data_format` (CBOR vs Pickle).
  - **Why this matters:** mismatching Modal's expected invocation/serialization path can route calls through older compatibility plumbing that may fail before user code runs, surfacing runtime errors such as `grpc.experimental` being missing.
- **Agent image `run_commands` + Dockerfile generation**
  - `Image::run_commands` values are rendered into Dockerfile `RUN` lines; literal newlines in Rust command strings can split instructions and cause parse errors.
  - For shell snippets like `printf`, use escaped `\\n` sequences in Rust strings instead of literal `\n`.
- **Volume upload destination paths**
  - `VolumeUploadFile.path` must be a file path (for example `/auth.json`), not a directory marker (`.` or `/`), or uploads fail with errors like `path "/." is a directory`.
- **Agent exec streaming boundary**
  - Keep stream-draining runtime logic in `agents::sandbox` (`drain_exec_stream_to_stdio` / `drain_exec_stream_to_writers`) so `main.rs` stays orchestration-focused and both CLI/server paths can reuse the same behavior.
  - Provide Codex-specific convenience wrappers in `agents::codex` (for example `stream_to_stdio` / `exec_to_stdio`) that delegate to sandbox output helpers.
- **Agent CLI sandbox lifecycle surface**
  - `crates/agents/src/main.rs` now exposes `agents up`, `agents list`, `agents down`, `agents exec`, and `agents stream` through `clap`.
  - `agents up` supports Git bootstrap inputs: `--repo`, optional `--branch` (default branch fallback), optional `--github-token` override (default: Modal secret `github` with `GITHUB_TOKEN`), and `--name` for both sandbox naming and workdir volume naming.
  - `agents up --repo` expects GitHub slug format `<owner>/<repo>` and derives clone URL (`https://github.com/<owner>/<repo>.git`) automatically.
  - `agents up --repo` no longer hard-requires a GitHub secret for public clones; it attempts authenticated clone when `GITHUB_TOKEN` is available, otherwise falls back to unauthenticated clone paths.
  - On `agents up`, repo bootstrap/clone runs asynchronously in the sandbox. The CLI returns immediately with clone tracking info (`run_id`, `pid`, log path, status path) while clone continues in the background.
  - `agents down` supports opt-in workdir cleanup via `--delete-workdir-volume`; default `down` behavior remains non-destructive (terminate sandbox only).
  - Cleanup guardrails: only default generated workdir names (`agent-<uuid>`) are candidates for auto-delete, and deletion additionally requires an app/environment-scoped ownership marker; custom/shared/unowned names are reported and skipped for manual cleanup.
  - `crates/agents/src/sandbox.rs` provides shared helpers for app-scoped sandbox listing and termination: `list_running_sandboxes`, `terminate_sandbox_by_id`, and `terminate_all_sandboxes`.
- **Agents crate/binary naming**
  - The CLI crate directory is `crates/agents` and the package/binary name is `agents` (for example, `cargo install --path crates/agents` installs an `agents` executable).
- **Cursor Agent CLI installation in sandbox images**
  - Official install command is `curl -fsSL https://cursor.com/install | bash`.
  - The installer creates `agent` and `cursor-agent` symlinks in `~/.local/bin`; keep `/root/.local/bin` on `PATH` in agent images.
- **AGI sandbox GitHub secret policy**
  - `crates/agi/src/sandbox.rs` always injects a GitHub secret for sandbox creation.
  - Precedence: local `GITHUB_TOKEN` environment variable (ephemeral secret) first, fallback to named Modal secret `github` with required key `GITHUB_TOKEN`.
- **AGI base image GitHub CLI installation**
  - `crates/agi/src/image.rs` installs `gh` from the official `cli.github.com` apt repository in the base image build path.
  - `nodejs` and `gh` are installed together after repository setup to keep layer rebuilds deterministic.
- **AGI sandbox tunnel info + default port policy**
  - `crates/agi/src/sandbox.rs` resolves create-time port settings with defaults: encrypted `[3000, 4093, 5174, 8000, 8080]`, unencrypted `[22]`, and optional H2 ports only when explicitly provided.
  - `crates/modal-rs/src/sandbox.rs` exposes tunnel metadata through `Sandbox::tunnels` / `SandboxService::tunnels` as a `HashMap<u32, SandboxTunnel>` keyed by container port; SSH command generation should use port `22` and the tunnel's unencrypted socket fields when present.
- **AGI `agi shell` exec behavior**
  - `crates/agi/src/cli.rs` adds `agi shell <id>` with `--cmd` (parsed via `shlex`) and `--pty` (default `true`).
  - `crates/agi/src/shell.rs` runs sandbox exec through `Sandbox::exec_stream`; interactive mode defaults to `/bin/bash`, enables Unix raw-terminal input when local stdin is a TTY, and uses latency-first PTY stdin flushing (immediate per-read chunk) while keeping non-PTY batching for throughput.
  - `crates/agi/src/shell.rs` uses per-chunk output flushing for PTY sessions (prompt responsiveness) and end-of-stream flushing for non-PTY sessions (better non-interactive throughput).
  - `crates/modal-rs/src/sandbox.rs` raises exec stream channel capacity (`mpsc`) to reduce backpressure during high-frequency PTY/non-PTY output.
  - Long-running `exec_stream` waits can hit ~60s task-command-router transport EOFs; `crates/modal-rs/src/sandbox.rs` now enables channel keepalives and retries `task_exec_wait` only for transient transport disconnect status codes/messages.
  - `agi shell --cmd ...` is treated as non-interactive: stdin is closed immediately after exec start.
  - `crates/agi/tests/shell_integration_benchmark.rs` provides an ignored live benchmark; run with `AGI_INTEGRATION_BENCH_SANDBOX_ID=<sb-id> cargo test -p agi integration_benchmark_non_interactive_shell -- --ignored --nocapture`.

## Knowledge

- Ratatui 0.30 notes for TUI scaffolding: `.codex/knowledge/ratatui-0.30-notes.md`
- Agent-local skill for Rust CLI ergonomics: `crates/agents/.codex/skills/rust-cli-clap-colored` (clap + colored patterns, references, and usage guidance).

## Specs & Automation

- SDK parity references and specs live under `tasks/` and `tasks/resources/`.
