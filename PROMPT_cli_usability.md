You are a coding agent working in the repo: /Users/mish/workspaces/experiments/modal-rs-parity-iter2

You have **zero prior context**. Start by reading all applicable AGENTS.md files:
- /Users/mish/workspaces/experiments/modal-rs-parity-iter2/AGENTS.md
- If you touch the SDK crate, also read /Users/mish/workspaces/experiments/modal-rs-parity-iter2/crates/modal-rs/AGENTS.md

Goal: implement the "Now — Usability" CLI tasks from tasks/ROADMAP.md (already added), focusing ONLY on CLI/usability features listed below. Avoid touching TUI files (handled by another session).

Tasks to implement (decision‑complete spec):

1) CLI-IMG-001 — `msh image build`
- Add a new command: `msh image build` that builds a Modal image and prints its image ID.
- CLI UX:
  - `msh image build [--dockerfile <path>] [--context <dir>] [--from <tag>] [--app <app>] [--command <cmd> ...]`
  - `--dockerfile` default: `<context>/Dockerfile`.
  - `--context` default: `.`.
  - If Dockerfile exists, parse it:
    - First `FROM <tag>` sets base tag; if more than one FROM, error (multi-stage not supported).
    - All subsequent non-empty, non-comment lines become Dockerfile commands.
  - If no Dockerfile is found, require at least one `--command` and a `--from` base tag.
  - Commands are passed to `Image::from_registry(base).dockerfile_commands(commands, ImageDockerfileCommandsOptions::default())`.
  - Build by calling `image.build(&mut client, &app)` and then print `image.id()?`.
  - Add `--app` (default "msh") to pick/create the App for image builds.
- Notes:
  - The SDK does NOT support local COPY/ADD; validation already rejects unsupported commands. Surface those errors clearly.

2) CLI-SAN-001 — Unnamed sandbox create
- `msh sandbox create` should no longer require a positional name.
- Change the CLI arg from required `name: String` to `name: Option<String>`.
- When `name` is None, do not set a name in `SandboxOptions`.
- Update CLI tests to ensure parsing works both with and without a name.

3) CLI-SAN-002 — Ports + timeouts on sandbox create
- Add flags on `msh sandbox create`:
  - `--port <u16>` (repeatable) for **encrypted** ports.
  - `--port-plain <u16>` (repeatable) for **unencrypted** ports.
  - `--idle-timeout <seconds>` (u32) distinct from `--timeout`.
- Wire these into `SandboxOptions` using the SDK’s existing port/timeout APIs. If SDK lacks helpers, use the underlying fields per SDK conventions.
- Update CLI tests for parsing these flags.

4) CLI-VOL-001 — Recursive volume download
- Extend `msh volume get` to support `--recursive`.
- Behavior:
  - If `--recursive` is set, treat `remote_path` as a directory and mirror its tree locally.
  - Use the SDK volume list-files helper (`VolumeService::list_files`) to enumerate entries.
  - For each file entry, download to local destination preserving structure.
  - Create directories as needed; honor existing `--force` (if file exists and !force -> error).
- Local destination defaults:
  - If user passes `local_destination`, use it as root.
  - Else default to current directory.
- Support `remote_path` of `/` to download entire volume.

5) CLI-SEC-001 — Secret update/upsert
- Add a subcommand `msh secret update` (or `upsert`) that overwrites an existing named secret (and creates it if missing).
- Use the same input sources as `create`: KEY=VALUE args, `--from-dotenv`, `--from-json`.
- Implement SDK helper in `crates/modal-rs/src/secret.rs` to support named secret upsert:
  - Use `SecretGetOrCreateRequest` with `deployment_name`, `environment_name`, and `env_dict`.
  - Return a `Secret` with name set.
- CLI should print: `Updated secret '<name>' (id: <id>)` (or Created if new; either is fine).
- Keep existing `msh secret create` behavior intact unless you need to refactor the parsing helper; do not break existing flags.

Files you will likely touch:
- `msh/src/cli.rs` (new Image command)
- `msh/src/main.rs` (dispatch new Image command)
- `msh/src/commands/image.rs` (new)
- `msh/src/commands/sandbox.rs`
- `msh/src/commands/volume.rs`
- `msh/src/commands/secret.rs`
- `crates/modal-rs/src/secret.rs`
- `msh/src/cli_tests.rs`
- `tasks/ROADMAP.md` (mark tasks as [~]/[x] if completed)

Testing requirements (per AGENTS.md):
- Run `cargo fmt --all`
- Run `cargo clippy -p modal-rs -- -D warnings`
- Run `cargo test -p modal-rs`
- Run `cargo build -p modal-rs --release`
- Run `cargo test -p msh`

Constraints:
- Do NOT edit TUI files (`msh/src/tui/*`).
- Keep changes focused to the CLI tasks above.
- Avoid non-ASCII in source unless already present.

Deliverable:
- Fully implemented CLI tasks above with tests updated.
- Update `tasks/ROADMAP.md` to mark tasks [~] or [x] as appropriate.
- Summarize key changes and test output in final response.
