# Repository Guidelines

## Workspace layout

This repository is a Rust **workspace**.

- `Cargo.toml`: workspace manifest (`edition = "2024"`).
- `crates/modal-rs/`: main SDK crate.
- `crates/asi/`: AI agent sandbox provisioning CLI. Documentation: `crates/asi/docs/`.
- `tasks/`: parity roadmap and reference notes.
  - `tasks/ROADMAP.md` is the source of truth for parity work.
  - `tasks/resources/` contains cross-SDK reference docs.
- `adrs/`: architecture decision records.

## Build, test, lint

**Always use `--release` for all `cargo build` invocations unless the user explicitly says
otherwise.** This applies to both `modal-rs` and `asi` crates.

Common commands:

- `cargo build -p modal-rs --release`
- `cargo build -p asi --release`
- `cargo test -p modal-rs`
- `cargo fmt --all`
- `cargo clippy -p modal-rs -- -D warnings`
- `cargo clippy -p asi -- -D warnings`

## Standard Agent Workflow

For each task, follow this sequence unless the request explicitly says otherwise:
1) Read the problem and inspect relevant files.
2) Plan the work and create clear subtasks.
3) Research/confirm behavior against docs or repo specs as needed.
4) Write tests and code (prefer tests first when feasible).
5) Run `cargo fmt --all`, `cargo clippy -p <crate> -- -D warnings`, `cargo test -p <crate>`, and `cargo build -p <crate> --release`.
6) Update docs/roadmaps/AGENTS.md when behavior or expectations change.

## Worktrees

- When a task references a specific git worktree path, run all commands from that worktree root and confirm with `git status --porcelain`.
- Prefer absolute paths in `apply_patch` edits when multiple worktrees are present, to avoid accidentally editing a different checkout.

## Knowledge Capture

**At the end of every conversation turn where research was performed or meaningful learnings
occurred, evaluate whether new information should be persisted.** Check:

- Did we discover API constraints, validation rules, or undocumented behavior? -> Add to
  the relevant `## <crate> notes` section in this file.
- Did we change CLI flags, config schema, source strategies, image resolution, or agent
  setup? -> Update the corresponding doc in `crates/asi/docs/`.
- Did we add or change a module, struct, or public API? -> Update the crate's notes section
  and any architecture docs.
- Did we learn something about Modal's API behavior (naming rules, secret handling, etc.)?
  -> Add to `## modalrs notes` or the relevant crate's notes section.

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

## modalrs notes

- Modal Rust CLI task list: `modalrs/TASKS.md`
- Volume browser paths should use `Path/PathBuf` with `path_slash` normalization before API calls (Modal volume paths are POSIX-style).
- `Image::env` shell-quotes values; avoid `$PATH` expansion in env values (use explicit paths or profile scripts).
- Volume upload remote bases may be absolute; normalize separators and trim trailing slashes without stripping a leading `/`.
- modalrs `secret create` currently uses `modal_rs::SecretService::from_map`, which creates an *ephemeral* secret; named secret creation still needs SDK support.
- modalrs `secret update`/`upsert` uses `SecretService::upsert` to overwrite or create named secrets.
- modalrs `image build` parses a local Dockerfile (single `FROM`) or uses `--from` plus `--command` to build via `Image::dockerfile_commands`.
- Image build layers: keep `apt-get update` and `apt-get install` in the same `RUN` with cleanup to avoid stale indices; prefer deterministic ordering of package/runtime lists for cache stability; wrap pipeline installs (`curl | sh`) in `bash -lc 'set -euo pipefail; ...'` and verify checksums when practical.
- modalrs `sandbox create` allows no name and supports `--port` (encrypted), `--port-plain` (unencrypted), and `--idle-timeout`.
- modalrs `sandbox create` defaults `--put-concurrency` to `max(num_cpus, 32)`.
- Sandbox filesystem access (no Volume required) is available via `ContainerFilesystemExec` + `ContainerFilesystemExecGetOutput` (requires `SandboxGetTaskId` to obtain `task_id`). Supports open/read/write/flush/close/seek, plus `ls`/`mkdir`/`rm`/`watch`; `ls` and `watch` output is JSON bytes (e.g., `{\"paths\": [...]}`).
- modalrs `volume get --recursive` mirrors a volume directory locally using `VolumeService::list_files`.
- `modal shell` (CLI parity) runs an interactive command in a container; it can attach to a running Container ID or Sandbox ID and uses a PTY-style streamed exec rather than SSH.
- Task command router currently exposes PTY start but no resize RPC; `modalrs shell` sets PTY size once.
- `modalrs shell` batches stdin writes (3ms/4KiB defaults) to reduce per-keystroke lag; adjust in `modalrs/src/commands/shell.rs` if needed.
- `modalrs shell` now polls TaskExecPoll alongside TaskExecWait to avoid hangs on `exit` when the wait RPC stalls; shutdown is driven by the first exit status that arrives.
- CLI env resolution falls back to the sole workspace environment (typically `main`) only when no default is configured; it should error if multiple environments exist.
- For onboarding and examples, see `modalrs/README.md`; keep that doc updated as features land.

## asi notes

- ASI documentation lives in `crates/asi/docs/` (index at `crates/asi/docs/README.md`).
- ASI uses a Clap CLI with subcommands: `asi create`, `asi exec`, and `asi image`.
  - **`asi create`**: sandbox provisioning. Flags: `--codex`, `--claude`, `--source`,
    `--no-local-changes`, `--image`, `--config`.
  - **`asi exec`**: run a command in a sandbox. Positional `<SANDBOX_ID>` or
    `--name` + `--app`, plus `--workdir`, `--timeout`, `--pty`, `--remote`, and `-- <CMD>`.
    When `--remote` is passed, the command is dispatched via the deployed Modal function
    (`asi/exec` in `functions/remote.py`) using `Function::remote_with` instead of direct
    sandbox exec.
  - **`asi image`**: manage agent container images. Flags: `--codex`, `--claude`, `--rebuild`,
    `--environment`. Without `--rebuild`, returns cached image ID from Modal Dict; with
    `--rebuild`, forces a fresh build. Delegates directly to `modal_rs::agent_images::*`
    (no separate `images.rs` module — the modal-rs crate already has the full
    `AgentImageBuilder` with `build_codex_image`, `get_codex_image`, etc.).
- Config file: `.agents/asi/config.toml` (relative to CWD); see `crates/asi/docs/config.md`.
- Module layout: `cli.rs` (Clap + Command enum + CreateArgs/ExecArgs/ImageArgs + SourceStrategy),
  `config.rs` (TOML + ResolvedConfig), `exec.rs` (sandbox exec logic + validation + `run_remote`),
  `git.rs` (local repo detection), `sandbox.rs` (sandbox creation + secrets), `source.rs`
  (git clone/patch + CWD upload), `main.rs` (subcommand dispatch).
- Image resolution chain: CLI `--image` > config `image_id` > Modal Dict `"image-config"`
  per-agent key (`codex`, `claude_code`). Dict values are fetched via typed `get::<String>()`.
- Source strategies: `git-clone` (default, with optional local patches), `upload-cwd`, `none`.
- `SourceStrategy` derives `Serialize`/`Deserialize` and uses `kebab-case` for JSON (e.g. `"git-clone"`).
- Sandbox naming: each sandbox is named `asi-{agent}-{index}` (e.g., `asi-codex-0`,
  `asi-claude-1`). Modal sandbox names must match `^[a-zA-Z0-9-_.]+$`, max 64 chars, and
  must not look like an App ID (`ap-...`).
- Both agent types inject a `"github"` Modal secret (`GITHUB_TOKEN`) at sandbox creation time.
  The git clone setup script uses `$GITHUB_TOKEN` from the sandbox environment (no separate
  per-exec secret injection needed).
- The git clone setup script ensures the repo workdir exists (`mkdir -p <workdir>`) before cloning.
- Claude Code sandboxes additionally inject a `"claude-code"` Modal secret with
  `CLAUDE_CODE_OAUTH_TOKEN` and set `IS_SANDBOX=1` as an environment variable.
- Codex sandboxes copy `~/.codex/auth.json` into the sandbox post-creation.
- The `modal_secret!` macro (in `sandbox.rs`) reduces boilerplate for fetching named secrets.
- Remote function invocation (`run_remote` in `exec.rs`): calls the deployed `exec` function
  in `functions/remote.py` (app name: `asi`). Uses `Function::remote_with` with positional
  args `(sandbox_id, cmd)` and keyword args (`pty`, `timeout`, `workdir`) via `HashMap`.
  The Python function handles shell-splitting, env vars, and secrets internally.
- `asi exec --remote` POSIX-quotes/joins argv into `cmd` (single-quote + `'"'"'` escaping) so
  Python `shlex.split(cmd)` round-trips tokens that contain spaces or quotes.
- The `build_*_image` functions in `modal_rs::agent_images` set `MODAL_FORCE_BUILD=1` env var
  to force Modal to rebuild even when layers might be cached.

## agi notes

- `.env` injection in agi is implemented by parsing `.env` locally and using `SecretService::from_map` (there is no `Secret::from_dotenv` helper in the Rust SDK).

## Knowledge

- Ratatui 0.30 notes for TUI scaffolding: `.codex/knowledge/ratatui-0.30-notes.md`

## Specs & Automation

- CLI parity specs live under `specs/` (see `specs/README.md`).
- Codex automation loop: `codex-loop.sh` consumes `specs/task-queue.md`.
