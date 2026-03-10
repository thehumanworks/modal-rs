# modalrs Simplify Codex Abstraction

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document follows the repository-local `docs/exec-plans/README.md` contract and the prior ExecPlan style already used in this repo.

## Purpose / Big Picture

This follow-up trims the first-pass Codex agent abstraction back to the surfaces that still make sense:

- `modalrs agent codex` should expose only `exec`, `stream`, and `spawn`.
- sandbox lifecycle should move to `modalrs sandbox up`, with a new `--agent|-a` selector that currently only accepts `codex`.
- spawned remote-task polling should move to a generic `modalrs sandbox poll <FUNCTION_ID>` command because function-call polling is not specific to Codex.

Success is visible from the CLI. From the repository root, these flows should parse and dispatch correctly:

    cargo run -p modalrs-cli -- sandbox up --app my-app --image-id im-123 --agent codex
    cargo run -p modalrs-cli -- agent codex exec --sandbox-id sb-123 "check tests"
    cargo run -p modalrs-cli -- agent codex spawn --sandbox-id sb-123 "fix clippy"
    cargo run -p modalrs-cli -- sandbox poll fc-123

## Progress

- [x] (2026-03-10 00:00Z) Reviewed the current `modalrs-cli` parser/dispatch, existing `ops::agent` polling flow, and the repository execution-plan conventions.
- [x] (2026-03-10 18:04Z) Patched the parser and dispatch so `agent codex` exposes only `exec|stream|spawn`, `sandbox up` is the primary lifecycle entrypoint, and `sandbox poll` owns generic function-call polling.
- [x] (2026-03-10 18:04Z) Refactored the polling path into `ops::poll_function_call`, tagged `sandbox up --agent codex` sandboxes with `modalrs-agent-kind=codex`, and updated parser/live tests plus durable docs.
- [x] (2026-03-10 18:04Z) Ran offline verification: `cargo fmt --all`, `cargo clippy -p modalrs-cli -- -D warnings`, `cargo test -p modalrs-cli`, `cargo build -p modalrs-cli --release`, `cargo clippy -p modal-rs -- -D warnings`, `cargo test -p modal-rs`, `cargo build -p modal-rs --release`, and `python3 scripts/validate-agent-harness.py` all passed.
- [x] (2026-03-10 18:04Z) Attempted live validation with `cargo test -p modalrs-cli --test agent_codex_live -- --ignored --nocapture`; first failure was missing `agpy` image-id lookup, so the harness was updated to use `modal_rs::agent_images::get_agent_image_id`, and the rerun then failed earlier on missing Modal configuration (`/root/.modal.toml` and `MODAL_*` overrides absent).
- [x] (2026-03-10 18:06Z) Committed the code/docs changes (`8fa7144`), pushed the branch to `origin/codex/simplify-codex-abstraction`, and prepared this plan for archival under `docs/exec-plans/completed/`.

## Surprises & Discoveries

- Observation: the local worktree is currently on branch `feat/simplify-codex-abstraction`, even though the task statement referred to `codex/simplify-codex-abstraction`.
  Evidence: `git status --porcelain=v1 -b` at task start reported `## feat/simplify-codex-abstraction`.

- Observation: the current `modalrs-cli` surface still exposes `agent codex up|down|exec|stream|spawn|poll`; there is no existing `sandbox up` command yet.
  Evidence: `crates/modalrs-cli/src/cli.rs` defines `CodexSubcommand::{Up,Down,Exec,Stream,Spawn,Poll}` and `SandboxSubcommand::{List,Create,Terminate,Tunnels,Shell,Ssh,Fs}`.

- Observation: the original live test harness still depended on external `agpy` for Codex image-id discovery even though the repository already exposes a non-building `modal_rs::agent_images` lookup.
  Evidence: the first ignored live run failed with `failed to run agpy i id --codex`, and `crates/modal-rs/src/agent_images.rs` already exports `get_agent_image_id(client, environment, AgentImageKind::Codex)`.

- Observation: this sandbox environment has no discoverable Modal credentials or config, so live Modal validation is blocked after offline verification.
  Evidence: `~/.modal.toml` is absent, `find /root -maxdepth 3 \( -name '.modal.toml' -o -name 'modal.toml' \)` returned nothing, `printenv | rg '^MODAL_'` returned nothing, and both `cargo run -p modalrs-cli -- --color never sandbox list --json` and the ignored live suite failed with `configuration error: failed to read Modal config at /root/.modal.toml`.

## Decision Log

- Decision: keep the implementation centered in `crates/modalrs-cli` without moving Codex lifecycle logic into the SDK.
  Rationale: this task is a CLI surface simplification, not an SDK abstraction change, and the existing `ops::agent` module already owns the relevant behavior.
  Date/Author: 2026-03-10 / Codex

- Decision: model `sandbox up` as a rename/semantic replacement for the current create-style flow rather than layering a second lifecycle command beside it.
  Rationale: the user explicitly asked for `modalrs sandbox up`; keeping both `create` and `up` would preserve overlapping lifecycle surfaces and undermine the simplification.
  Date/Author: 2026-03-10 / Codex

- Decision: move function-call polling to `sandbox poll` and keep the transport generic.
  Rationale: the underlying `FunctionCall::from_id(...).poll(...)` flow is agent-agnostic, so the CLI should reflect that boundary.
  Date/Author: 2026-03-10 / Codex

- Decision: make `sandbox up --agent codex` tag the sandbox with `modalrs-agent-kind=codex` instead of trying to preserve the removed `agent codex up` repo/bootstrap/managed-volume abstraction.
  Rationale: the user asked only for the new selector, not for the old lifecycle abstraction to move intact; tagging preserves a concrete signal that the sandbox is Codex-targeted without keeping the extra CLI surface.
  Date/Author: 2026-03-10 / Codex

## Verification Steps

- `cargo fmt --all`
- `cargo clippy -p modalrs-cli -- -D warnings`
- `cargo test -p modalrs-cli`
- `cargo build -p modalrs-cli --release`
- `cargo clippy -p modal-rs -- -D warnings` if SDK files change
- `cargo test -p modal-rs` if SDK files change
- `cargo build -p modal-rs --release` if SDK files change
- `python3 scripts/validate-agent-harness.py`
- Tightest meaningful CLI runtime validation for `sandbox up`, `agent codex spawn`, and `sandbox poll`, with cleanup recorded

## Outcomes & Retrospective

Implementation, offline verification, and branch handoff are complete. Live validation remains blocked in this environment by missing Modal credentials/config rather than by code defects in this branch; the live harness itself was improved to stop depending on external `agpy` for Codex image-id discovery.
