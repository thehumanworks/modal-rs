# modalrs Agent Codex Command

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.agents/skills/exec-plan/references/PLANS.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this work lands, `modalrs` will have a first-class `agent` command family for Codex sandboxes instead of forcing operators to stitch together `sandbox`, `shell`, `container`, and external `agpy` calls manually. A user will be able to start a Codex-ready sandbox, optionally attach a workdir volume, optionally clone a repository into that workdir, run Codex interactively or non-interactively inside the sandbox, start a long-running remote Codex task, and poll that task by ID.

Success is visible from the command line. From the repository root, a user should be able to run commands like:

    cargo run -p modalrs-cli -- agent codex up --repo thehumanworks/modal-rs --with-volume my-vol
    cargo run -p modalrs-cli -- agent codex exec --sandbox-id sb-123 "run cargo test -p modal-rs"
    cargo run -p modalrs-cli -- agent codex spawn --sandbox-id sb-123 "fix the failing shell tests"
    cargo run -p modalrs-cli -- agent codex poll fc-123
    cargo run -p modalrs-cli -- agent codex down --sandbox-id sb-123 --cleanup-volume

The first iteration is intentionally narrow. It only targets Codex. It uses existing Rust SDK primitives for sandbox lifecycle and direct exec/stream behavior, and it is allowed to reuse already-deployed `agpy` Modal functions where this repository does not yet have a safe Rust-native equivalent.

## Progress

- [x] (2026-03-10 13:55Z) Read the ExecPlan contract and existing plan style in `docs/exec-plans/`.
- [x] (2026-03-10 13:55Z) Reviewed current `modalrs-cli` command/ops structure in `crates/modalrs-cli/src/cli.rs`, `crates/modalrs-cli/src/ops/mod.rs`, and `crates/modalrs-cli/src/ops/shell.rs`.
- [x] (2026-03-10 13:55Z) Reviewed relevant SDK surface in `crates/modal-rs/src/sandbox.rs`, `crates/modal-rs/src/function.rs`, and `crates/modal-rs/src/agent_images.rs`.
- [x] (2026-03-10 13:55Z) Reviewed repository ADR `crates/modal-rs/adrs/003-agents-sandbox-lifecycle.md` and extracted the lifecycle choices that still matter for this CLI work.
- [x] (2026-03-10 13:55Z) Reviewed the nearby `agpy` implementation and captured the external facts this plan needs without requiring future implementers to reopen that repository.
- [x] (2026-03-10 13:55Z) Confirmed that the Rust SDK can invoke deployed Modal functions by name and poll spawned function calls, so the fallback to deployed `agpy` functions is feasible from Rust.
- [x] (2026-03-10 16:32Z) Added the top-level `agent` command tree plus `agent codex up|down|exec|stream|spawn|poll` parser surface in `crates/modalrs-cli/src/cli.rs`.
- [x] (2026-03-10 16:32Z) Added `crates/modalrs-cli/src/ops/agent.rs` and moved all first-pass Codex-agent orchestration there.
- [x] (2026-03-10 16:32Z) Implemented `agent codex up` / `down` with managed-volume detection, cached default-image lookup, repo-derived workdirs, sandbox tagging, conservative volume cleanup, and a default app name of `modalrs-agent`.
- [x] (2026-03-10 16:32Z) Implemented buffered `agent codex exec` and live `agent codex stream` on top of shared sandbox exec transport after `agpy-remote.setup_codex_auth`.
- [x] (2026-03-10 16:32Z) Implemented `agent codex spawn` / `poll` using deployed `agpy-remote.codex_exec` and `modal-rs` function-call lookup/polling.
- [x] (2026-03-10 16:32Z) Added parser/unit coverage plus ignored live tests in `crates/modalrs-cli/tests/agent_codex_live.rs`.
- [x] (2026-03-10 16:32Z) Updated `AGENTS.md`, `docs/product-specs/modal-rs-surface.md`, and `docs/quality/integration-validation.md` for the shipped surface and validation contract.
- [x] (2026-03-10 17:20Z) Ran the full offline verification ladder; `cargo test -p modalrs-cli`, `cargo build -p modalrs-cli --release`, `cargo test -p modal-rs`, `cargo build -p modal-rs --release`, and `python3 scripts/validate-agent-harness.py` passed.
- [x] (2026-03-10 17:32Z) Confirmed `cargo clippy -p modalrs-cli -- -D warnings` passes on the final branch state; `cargo clippy -p modal-rs -- -D warnings` remains blocked by pre-existing large-enum-variant findings in unrelated `crates/modal-rs/src/function.rs` work already present in the dirty tree.
- [x] (2026-03-10 17:20Z) Ran real ignored `agent_codex_live` validation: `up/down` now passes end to end; `exec/stream` and `spawn/poll` both reach `agpy-remote.setup_codex_auth` and fail on an external 401 from the deployed Codex auth proxy.
- [x] (2026-03-10 17:48Z) Committed the feature branch state (`f73aa48`), pushed `codex/modalrs-agent-codex-command`, opened PR [#26](https://github.com/thehumanworks/modal-rs/pull/26), and moved this ExecPlan to `docs/exec-plans/completed/`.

## Surprises & Discoveries

- Observation: `modalrs-cli` already has a stable PTY/non-PTY sandbox exec transport in `crates/modalrs-cli/src/ops/shell.rs`, so direct Codex `exec` and `stream` do not need a new streaming stack.
  Evidence: `run_shell` in `crates/modalrs-cli/src/ops/shell.rs` already opens a sandbox exec stream, manages PTY sizing, forwards stdin, and joins stdout/stderr/wait tasks.

- Observation: `modal-rs` already has typed support for invoking deployed Modal functions by name and polling spawned function calls by ID.
  Evidence: `crates/modal-rs/src/function.rs` defines `Function::spawn`, `FunctionCall::from_id`, and `FunctionCall::poll`, and `crates/modal-rs/examples/spawn_poll_function.rs` shows the flow against a deployed `codex_exec` function.

- Observation: `modal_rs::agent_images` is already the correct ownership boundary for Codex image lookup, but its current public surface mixes “lookup the stored ID” and “maybe build now” behaviors.
  Evidence: `crates/modal-rs/src/agent_images.rs` exposes `get_codex_image(...)`, which can build, and also exposes `get_image_id(...)` plus `AgentImageKind::Codex.key()`, which can return the latest stored Codex image ID without forcing a rebuild.

- Observation: the Rust repo has no local helper today that writes `/root/.codex/auth.json` into a sandbox, but `agpy-remote` already exposes a deployed function that performs that bootstrap safely.
  Evidence: `agpy`’s remote helper set includes `setup_codex_auth`, which writes a validated auth payload into `/root/.codex/auth.json`. Local Rust code in this repository does not expose an equivalent helper yet.

- Observation: `agpy` uses extra metadata to remember agent ownership and attached workdir volumes, but `modal-rs` already exposes sandbox tags and tag mutation, which is enough for this CLI to track “managed Codex sandbox” ownership without adding a new metadata service.
  Evidence: `crates/modal-rs/src/sandbox.rs` defines `SandboxTag`, returns tags in `SandboxInfo`, and exposes `Sandbox::set_tags`.

- Observation: the accepted ADR for agent lifecycle in this repository prefers explicit opt-in volume deletion and shorter repo input syntax, but also prefers asynchronous repo bootstrap.
  Evidence: `crates/modal-rs/adrs/003-agents-sandbox-lifecycle.md`.

- Observation: `SandboxExecOptions` already exposes both buffered exec and live `exec_stream` primitives, so `agent codex exec` and `agent codex stream` can share one command builder while still producing different output behavior.
  Evidence: `crates/modal-rs/src/sandbox.rs` defines both `SandboxService::exec` and `SandboxService::exec_stream`, and `crates/modalrs-cli/src/ops/shell.rs` now reuses the same stream-forwarding path through `run_exec_stream`.

- Observation: the plan did not specify which Modal app should own CLI-managed Codex sandboxes, but the existing CLI already uses fixed default app names for other lifecycle surfaces.
  Evidence: `crates/modalrs-cli/src/ops/shell.rs` defaults launch sandboxes to `modalrs-shell`, and `crates/modalrs-cli/src/ops/image.rs` defaults image builds to `modalrs-image-build`.

- Observation: the deployed `agpy-remote.init_repo_from_github` helper in this environment rejects the Rust SDK keyword-style invocation path and succeeds only when called positionally, and it expects `GITHUB_TOKEN` to exist in the target sandbox.
  Evidence: early live runs failed first with `TypeError(... argument after * must be an iterable, not NoneType)` and then with `git clone failed ... Invalid username or token` until the CLI switched to positional invocation and auto-attached the `github` secret for `--repo`.

- Observation: the remaining live failures are external to this branch: `agpy-remote.setup_codex_auth` reaches the deployed `codex-auth-proxy` endpoint but receives `401 Unauthorized` before any sandbox exec begins.
  Evidence: both `agent_codex_exec_and_stream_live` and `agent_codex_spawn_and_poll_live` fail with `HTTPError('401 Client Error: Unauthorized for url: https://tomas-5909--codex-auth-proxy-web-app.modal.run/auth')` from `src/agpy/remote.py`.

## Decision Log

- Decision: Implement the new surface as a top-level `agent` command family with a nested `codex` subcommand, even though only Codex is supported in this iteration.
  Rationale: The user requested `modalrs agent codex ...`, and the extra nesting keeps the command tree extensible for future Claude/Gemini/Opencode work without renaming the surface later.
  Date/Author: 2026-03-10 / Codex

- Decision: Put the orchestration logic in a new `crates/modalrs-cli/src/ops/agent.rs` module instead of growing `crates/modalrs-cli/src/ops/mod.rs`.
  Rationale: the new surface combines sandbox lifecycle, volume policy, auth bootstrap, remote function calls, command rendering, and polling. Folding that into `ops/mod.rs` would make the current monolith harder to navigate and test.
  Date/Author: 2026-03-10 / Codex

- Decision: Use sandbox tags as the managed-ownership store for Codex sandboxes and attached workdir volumes.
  Rationale: the SDK already supports reading and writing sandbox tags. That keeps the first iteration self-contained inside `modal-rs` instead of adding a new Modal Dict schema or depending on `agpy` metadata conventions.
  Date/Author: 2026-03-10 / Codex

- Decision: Resolve the default Codex image through `modal_rs::agent_images` using a non-building cached-ID lookup path when `--image-id` is omitted. If the current public helper surface is too generic, add one small explicit helper for “latest stored agent image ID” rather than shelling out to `agpy`.
  Rationale: `agent_images` is the repository-owned abstraction for Codex images and already stores the latest kind-level ID under the stable `codex` key. The real requirement is “return the existing image ID without rebuilding”, not “run agpy as a subprocess”.
  Date/Author: 2026-03-10 / Codex

- Decision: Keep `agent codex exec` and `agent codex stream` local to `modalrs` after a bootstrap step that invokes the deployed `agpy-remote.setup_codex_auth` helper.
  Rationale: the requirement says these commands should call the Codex CLI via sandbox exec. The Rust CLI already has the needed exec transport; only Codex auth bootstrap is missing locally today.
  Date/Author: 2026-03-10 / Codex

- Decision: Implement `agent codex spawn` and `agent codex poll` using the deployed `agpy-remote.codex_exec` function and the Rust SDK’s function-call APIs instead of inventing a new remote-task mechanism in this first pass.
  Rationale: the user explicitly allowed reuse of already-deployed `agpy` remote functions if the Rust SDK does not yet offer the exact remote-task abstraction. The Rust SDK can already spawn and poll those function calls safely.
  Date/Author: 2026-03-10 / Codex

- Decision: Require `--sandbox-id` for `agent codex exec`, `agent codex stream`, and `agent codex spawn` in this first iteration.
  Rationale: the request defines lifecycle/default flags only for `up`. Implicit sandbox creation for task commands would introduce another layer of defaults, cleanup policy, and ambiguity that is not specified here. Requiring an explicit target keeps the first iteration predictable.
  Date/Author: 2026-03-10 / Codex

- Decision: Make `agent codex up --repo` schedule repo bootstrap asynchronously via a spawned `agpy-remote.init_repo_from_github` function call.
  Rationale: startup latency for `agent codex up` matters more than waiting for checkout completion in the CLI path. The CLI can still fail fast when the background bootstrap cannot be enqueued, while returning the sandbox ID immediately after Modal accepts the clone task.
  Date/Author: 2026-03-10 / Codex

- Decision: Use the default Modal app name `modalrs-agent` for CLI-managed Codex sandboxes.
  Rationale: the plan did not expose an `--app` flag or another ownership source, while the existing CLI already uses stable default app names for shell and image-build flows. A dedicated CLI-owned app keeps `agent codex up` zero-config without overloading `agpy-remote`.
  Date/Author: 2026-03-10 / Codex

- Decision: Auto-attach the `github` Modal secret for `agent codex up --repo ...` when the caller did not already provide it.
  Rationale: the deployed repo-bootstrap helper clones through HTTPS credentials inside the sandbox and currently fails without `GITHUB_TOKEN`, even for the public repo validation path used by this plan. Defaulting the existing `github` secret keeps the first-pass CLI contract usable without adding a new flag.
  Date/Author: 2026-03-10 / Codex

## Outcomes & Retrospective

Implementation, offline verification, docs sync, branch push, and PR handoff are complete. The only remaining gap is the external auth-bootstrap blocker for `exec/stream` and `spawn/poll`, which lives in the deployed `agpy-remote` / `codex-auth-proxy` dependency chain rather than this branch.

## Context and Orientation

`modalrs-cli` currently has no `agent` command family. The relevant command-parsing file is `crates/modalrs-cli/src/cli.rs`. Most Modal-facing helpers live in `crates/modalrs-cli/src/ops/mod.rs`. Shell and direct sandbox exec behavior live in `crates/modalrs-cli/src/ops/shell.rs`.

The Rust SDK side already provides the lower-level building blocks needed for most of this plan:

- `crates/modal-rs/src/sandbox.rs` creates, lists, tags, terminates, and execs into sandboxes.
- `crates/modal-rs/src/function.rs` looks up deployed Modal functions by name, spawns remote calls, and polls function-call IDs.
- `crates/modal-rs/src/volume.rs` supports named volume lookup/create/delete and mount configuration.
- `crates/modal-rs/src/agent_images.rs` defines agent-image helpers, but those helpers are not the authoritative default-image contract for this first iteration.

There is also a nearby local reference implementation in another repository, `agpy`, but this plan does not require the implementer to reopen that repository. The only facts that matter are embedded here:

- The deployed Modal app name for remote helpers is `agpy-remote`.
- The remote helper `setup_codex_auth(sandbox_id)` writes a valid `/root/.codex/auth.json` into the target sandbox.
- The remote helper `init_repo_from_github(sandbox_id, repo, branch, workdir, ...)` clones `https://github.com/<repo>.git` into the target workdir.
- The remote helper `codex_exec(...)` is a deployed Modal function whose spawned call ID can be polled until completion.

In this plan, a “managed Codex sandbox” means a sandbox that `modalrs agent codex up` created and then tagged as owned by this CLI surface. A “managed workdir volume” means a named volume attached at the sandbox workdir that this CLI created itself rather than merely reusing. A “remote Codex task” means a spawned Modal function call, not a raw sandbox subprocess ID. The task ID shown to users for `spawn`/`poll` is therefore a Modal function-call ID such as `fc-...`.

The key repository files for this work are:

    crates/modalrs-cli/src/cli.rs
    crates/modalrs-cli/src/ops/mod.rs
    crates/modalrs-cli/src/ops/shell.rs
    crates/modal-rs/src/sandbox.rs
    crates/modal-rs/src/function.rs
    crates/modal-rs/src/volume.rs
    crates/modal-rs/src/agent_images.rs
    crates/modal-rs/adrs/003-agents-sandbox-lifecycle.md
    AGENTS.md
    docs/quality/integration-validation.md

## Milestones

### Milestone 1: Command surface and managed metadata

At the end of this milestone, `modalrs` parses the full `agent codex` command tree and has a dedicated ops module with typed request/response structs for `up`, `down`, `exec`, `stream`, `spawn`, and `poll`. The code will not yet be complete, but the structure will make the remaining lifecycle and task work easy to place and test.

This milestone must also settle the managed-metadata contract. After `up` creates a sandbox, the CLI should write a stable tag set that includes at least the agent kind (`codex`), whether the workdir volume is managed by `modalrs`, and the attached volume name when present. Those tags are the sole source of truth for default `down` behavior.

Acceptance for this milestone is local and structural: clap parsing tests pass, typed ops interfaces compile, and the chosen tag schema is recorded in both code comments and this plan.

### Milestone 2: Lifecycle, workdir volume, and direct exec/stream

At the end of this milestone, a user can create and tear down managed Codex sandboxes and run Codex inside them directly through sandbox exec. `up` must handle workdir selection, named-volume attach-or-create, `--repo` cloning, `--secret`, `--env`, timeout flags, PTY selection, and optional explicit image ID. If `--image-id` is absent, the CLI must resolve the default image through `agpy i id --codex`.

`down` must terminate either all running managed Codex sandboxes or the explicitly named ones. When `--cleanup-volume` is not present, it must never delete volumes. When `--cleanup-volume` is present, it may delete only volumes that this CLI both created and tagged as managed.

`exec` and `stream` must first ensure Codex auth is installed in the sandbox by calling the deployed `agpy-remote.setup_codex_auth` helper, then run the Codex CLI inside the sandbox using the existing Rust exec transport. Acceptance is behavioral: non-interactive exec prints Codex output and exits with the sandbox subprocess exit status; streaming mode emits live chunks instead of buffering until exit.

### Milestone 3: Remote spawn/poll and live validation

At the end of this milestone, `spawn` returns a remote task ID and `poll` reports its status until completion. `spawn` must call the deployed `agpy-remote.codex_exec` function through the Rust SDK, passing the target sandbox ID and all supported execution options. `poll` must treat the returned ID as a Modal function-call ID, use `FunctionCall::from_id`, and surface the states `pending`, `completed`, and `expired` at minimum.

This milestone also adds ignored integration tests that create real Codex sandboxes, run direct exec or stream, run a spawned remote task, and then clean up all created sandboxes and volumes. The implementation is not complete until those tests or an equivalent manual smoke test pass and the cleanup result is recorded.

## Plan of Work

Start in `crates/modalrs-cli/src/cli.rs`. Add a new top-level `Command::Agent(AgentCommand)` branch. Under it, define a nested `AgentSubcommand::Codex(CodexCommand)` and then the six required subcommands:

- `Up(AgentCodexUpArgs)`
- `Down(AgentCodexDownArgs)`
- `Exec(AgentCodexExecArgs)`
- `Stream(AgentCodexStreamArgs)`
- `Spawn(AgentCodexSpawnArgs)`
- `Poll(AgentCodexPollArgs)`

Keep the command tree explicit even if some argument sets overlap, because the first iteration has different runtime behavior for direct exec versus remote spawn. For `up`, define the flags exactly as requested: `--with-volume`, `--workdir`, `--repo`, `--branch`, `--timeout`, `--idle-timeout`, repeatable `--secret`, repeatable `--env`, `--pty`, and `--image-id`. When `--repo` is present, compute the default workdir from the repository slug by taking the final path component and prefixing it with `/`, so `thehumanworks/modal-rs` becomes `/modal-rs`. When `--repo` is absent, default workdir remains `/workdir`.

Create `crates/modalrs-cli/src/ops/agent.rs` and re-export it from `crates/modalrs-cli/src/ops/mod.rs`. This new module owns all agent-specific orchestration. Define typed inputs such as `AgentCodexUpInput`, `AgentCodexDownInput`, `AgentCodexExecInput`, `AgentCodexSpawnInput`, and `AgentCodexPollInput`. The CLI parser should convert raw clap args into these types before calling ops functions.

Implement image resolution first because every command depends on it. Add a helper that returns the chosen image ID as follows:

1. If `--image-id` was supplied, use it directly.
2. Otherwise look up the latest stored Codex image ID through `crates/modal-rs/src/agent_images.rs`.
3. Prefer an explicit helper such as `get_agent_image_id(client, environment, AgentImageKind::Codex)` if added in this change; otherwise wrap the existing `get_image_id(client, environment, AgentImageKind::Codex.key())` in one CLI-local helper so the rest of the CLI never hardcodes the raw key string.
4. Trim and validate that the result looks like an image ID (`im-...`).
5. If there is no stored Codex image ID, fail with a clear message that tells the user either to pass `--image-id` explicitly or to populate the cached agent image ID first.

Do not silently call `modal_rs::agent_images::get_codex_image` in this first iteration. That helper can build images, which changes the user-facing default from “reuse the known pre-built Codex image” to “maybe build a new image now”.

Implement managed workdir volume behavior next. When `--with-volume` is present, resolve the named volume in the current Modal environment. Check whether it exists already. If it does not, create it as a V2 volume and mark it as CLI-managed. If it already exists, mount it but do not mark it as managed. After sandbox creation, write tags onto the sandbox that record:

- agent kind = `codex`
- workdir path
- attached volume name if any
- whether the attached volume is managed by `modalrs`
- repo slug if any

The exact tag names should use a stable `modalrs-agent-*` prefix, for example `modalrs-agent-kind=codex` and `modalrs-agent-volume-managed=true`. Keep the tag names ASCII and document them in code comments near the helper that writes them.

For `up`, build on the existing sandbox creation APIs instead of inventing a second lifecycle stack. Reuse the current secret-name resolution pattern from `crates/modalrs-cli/src/ops/mod.rs`. Pass `env`, `workdir`, timeout, idle-timeout, and PTY-adjacent settings into `SandboxOptions`. Ensure port 22 is open so future SSH or shell workflows remain compatible with these agent sandboxes. After the sandbox exists, if `--repo` was provided, call the deployed `agpy-remote.init_repo_from_github` helper asynchronously with `Function::spawn` and return after the clone task has been accepted instead of waiting for checkout completion.

For `down`, list current sandboxes in the active environment and filter them by the `modalrs-agent-kind=codex` tag unless specific `--sandbox-id` values were supplied. Terminate those sandboxes. If `--cleanup-volume` is present, inspect the sandbox tags first and delete the tagged volume only when the tags say it is CLI-managed. If a requested sandbox has no tags, or the tags say the volume is reused rather than managed, terminate the sandbox but skip volume deletion and print that decision.

For direct execution, add a helper that builds the Codex CLI command from the user prompt and runtime flags. Do not duplicate the whole `agpy` command-building stack. Keep the first iteration small: positional `prompt` plus optional `--model`, optional `--reasoning-effort`, optional `--developer-instructions`, optional repeatable `--env`, optional repeatable `--secret`, optional `--timeout`, and optional `--workdir`. Before running the command, call the deployed `agpy-remote.setup_codex_auth` helper for the target sandbox and wait for success. Then reuse the existing `run_shell` transport or a close sibling helper in `crates/modalrs-cli/src/ops/shell.rs` so PTY and non-PTY behavior remain consistent with the rest of the CLI.

For `spawn`, define the user-visible task ID as the function-call ID returned by spawning the deployed `agpy-remote.codex_exec` function. Resolve the target sandbox ID, call `setup_codex_auth` first, then look up `agpy-remote.codex_exec` through the Rust SDK’s function lookup API and call `.spawn(...)`. Return the function-call ID to the user in both plain text and structured internal form. `poll` then uses `FunctionCall::from_id` and repeated `poll` or timed `get` calls to surface task state. Match the states already proven in `agpy`: `pending`, `completed`, and `expired`. When completed, print the returned content and whether it represents an error.

After the core behavior exists, update docs. Add notes in `AGENTS.md` describing the new `modalrs agent codex` surface, the default-image resolution contract, and the fact that spawn task IDs are Modal function-call IDs. Update product specs if the CLI public surface document tracks commands at this level. If integration validation requires new fixture notes, update `docs/quality/integration-validation.md`.

## Concrete Steps

Run all commands from `/Users/mish/sandboxes/modal-rs`.

Inspect the existing command and ops layout before editing:

    sed -n '1,260p' crates/modalrs-cli/src/cli.rs
    sed -n '1,260p' crates/modalrs-cli/src/ops/mod.rs
    sed -n '80,220p' crates/modalrs-cli/src/ops/shell.rs
    sed -n '1,260p' crates/modal-rs/src/function.rs
    sed -n '1,240p' crates/modal-rs/src/sandbox.rs

Add the new agent ops module and wire it into the CLI:

    rg -n "enum Command|run_shell_command|run_sandbox_command" crates/modalrs-cli/src/cli.rs
    rg -n "pub mod" crates/modalrs-cli/src/ops

Targeted parser and unit tests during implementation:

    cargo test -p modalrs-cli parses_agent_codex_up_defaults -- --exact
    cargo test -p modalrs-cli parses_agent_codex_down_cleanup_volume -- --exact
    cargo test -p modalrs-cli parses_agent_codex_spawn_requires_sandbox -- --exact
    cargo test -p modalrs-cli agent_codex_poll_parses_task_id -- --exact
    cargo test -p modalrs-cli agent_ops_resolve_default_codex_image_id -- --exact
    cargo test -p modalrs-cli agent_ops_filters_managed_codex_sandboxes -- --exact
    cargo test -p modalrs-cli agent_ops_skips_reused_volume_cleanup -- --exact

Full repository verification after implementation:

    cargo fmt --all
    cargo clippy -p modalrs-cli -- -D warnings
    cargo test -p modalrs-cli
    cargo build -p modalrs-cli --release
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release
    python3 scripts/validate-agent-harness.py

Ignored live validation to add and run before closing the plan:

    cargo test -p modalrs-cli agent_codex_up_and_down_live -- --ignored --exact --nocapture
    cargo test -p modalrs-cli agent_codex_exec_and_stream_live -- --ignored --exact --nocapture
    cargo test -p modalrs-cli agent_codex_spawn_and_poll_live -- --ignored --exact --nocapture

Expected behavioral transcript after implementation:

    $ cargo run -p modalrs-cli -- agent codex up --repo thehumanworks/modal-rs --with-volume modalrs-agent-demo
    created sb-...
    workdir /modal-rs
    volume modalrs-agent-demo

    $ cargo run -p modalrs-cli -- agent codex spawn --sandbox-id sb-... "summarize the failing tests"
    task fc-...

    $ cargo run -p modalrs-cli -- agent codex poll fc-...
    status pending

    $ cargo run -p modalrs-cli -- agent codex down --sandbox-id sb-... --cleanup-volume
    terminated sb-...
    deleted volume modalrs-agent-demo

## Validation and Acceptance

Acceptance is behavioral, not structural. The implementation is complete only when a user can do all of the following:

1. Run `modalrs agent codex up` with no `--image-id` and get a Codex-ready sandbox using the default image resolved from the cached `modal_rs::agent_images` Codex image ID without triggering a build.
2. Run `modalrs agent codex up --with-volume NAME` and get a sandbox whose workdir is backed by that volume.
3. Run `modalrs agent codex up --repo OWNER/REPO` and observe that `up` returns the sandbox ID promptly while the repository is cloned into the derived workdir shortly afterward.
4. Run `modalrs agent codex exec --sandbox-id sb-... "..."` and see buffered Codex output returned via sandbox exec.
5. Run `modalrs agent codex stream --sandbox-id sb-... "..."` and see live output chunks via sandbox exec.
6. Run `modalrs agent codex spawn --sandbox-id sb-... "..."` and receive a task ID that is a Modal function-call ID.
7. Run `modalrs agent codex poll <TASK_ID>` repeatedly until it reports `completed` or `expired`.
8. Run `modalrs agent codex down` with no sandbox ID and observe that only managed Codex sandboxes are terminated.
9. Run `modalrs agent codex down --cleanup-volume` and observe that only CLI-managed workdir volumes are deleted.

Offline testing must cover clap parsing, default-image resolution, tag-based sandbox filtering, managed-versus-reused volume cleanup, and task-ID polling behavior. Ignored live integration tests must prove real sandbox creation, repository bootstrap, direct exec/stream, remote spawn/poll, and cleanup of every created resource. Because this feature changes runtime behavior and external Modal interactions, unit tests and builds alone are not sufficient.

The final implementation report must state:

- whether validation was automated or manual,
- the exact commands run,
- the observed result,
- the resources created,
- the cleanup result.

## Idempotence and Recovery

The plan is safe to implement incrementally. Parser changes are local and reversible. Tag-based metadata is additive: if tag writing fails during early development, the sandbox still exists and can be terminated manually by ID.

Volume cleanup must remain conservative. If a live run creates a new managed volume and later fails before tags are written, do not guess. Leave the volume in place, print its name, and delete it manually only after confirming it is not shared. If a live test creates a sandbox and then fails before normal teardown, terminate the sandbox by explicit ID before retrying. If `--repo` clone fails after sandbox creation, terminate the sandbox unless the operator passed a named volume that must be preserved.

Repeated `up` calls are allowed and should create distinct sandboxes unless the user explicitly reuses a volume name. Repeated `down` calls should tolerate “already gone” resources without turning cleanup into a fatal error.

## Artifacts and Notes

Research snapshot captured before implementation:

    Relevant existing Rust surfaces:
    - sandbox create/list/terminate/tags/exec: crates/modal-rs/src/sandbox.rs
    - function spawn/from_id/poll: crates/modal-rs/src/function.rs
    - existing sandbox exec transport: crates/modalrs-cli/src/ops/shell.rs
    - current CLI command tree: crates/modalrs-cli/src/cli.rs

    External facts embedded from agpy:
    - remote app name = agpy-remote
    - setup_codex_auth(sandbox_id) writes /root/.codex/auth.json
    - init_repo_from_github(...) clones a GitHub repo into the sandbox workdir
    - codex_exec(...) can be spawned and later polled by function-call ID

Implementation artifacts captured so far:

    Offline tests:
    - cargo test -p modalrs-cli
      Result: passed, including new parser/unit coverage and the ignored `agent_codex_live` test registration.
    - cargo build -p modalrs-cli --release
      Result: passed.
    - cargo test -p modal-rs
      Result: passed.
    - cargo build -p modal-rs --release
      Result: passed.
    - python3 scripts/validate-agent-harness.py
      Result: passed.

    Offline lint:
    - cargo clippy -p modalrs-cli -- -D warnings
      Result: passed after replacing one local `iter().cloned().collect::<Vec<_>>()` call with `to_vec()`.
    - cargo clippy -p modal-rs -- -D warnings
      Result: still fails on pre-existing `large_enum_variant` findings in unrelated `crates/modal-rs/src/function.rs` prepared-deployment work already present in the dirty tree.

    New files/modules:
    - crates/modalrs-cli/src/ops/agent.rs
    - crates/modalrs-cli/tests/agent_codex_live.rs

    Narrow SDK addition:
    - crates/modal-rs/src/agent_images.rs now exposes get_agent_image_id(...) for non-building cached lookup.

    Live validation:
    - cargo test -p modalrs-cli agent_codex_up_and_down_live -- --ignored --exact --nocapture
      Result: passed after fixing Modal not-found detection, switching repo bootstrap to positional invocation, auto-attaching the `github` secret for `--repo`, and making the live cleanup assertions poll for eventual control-plane consistency.
      Resources created: sandboxes `sb-PM3q6wNFNQpd1AdCuGkfSC`, `sb-oRrFGvXKQ7goA3cagICOsL`, `sb-6Tg88M9rQr2p1EZeKD3011`, `sb-lLR6ADaDs2G6N5sDN6U4TZ`, plus managed volumes `modalrs-agent-codex-live-3da3a59fcef142f18a0efe2ebf7c8523`, `modalrs-agent-codex-live-85f8d1187e9b45c592dccc22ccb7e778`, and the final passing fixture's generated sandbox/volume.
      Cleanup result: the failed-attempt sandboxes were terminated via `modalrs agent codex down --cleanup-volume`; the two leaked managed volumes were deleted explicitly with `modalrs volume delete`; the final passing run cleaned up its sandbox/volume inside the test and a final `modalrs agent codex down --cleanup-volume` sweep reported no remaining managed Codex sandboxes.
    - cargo test -p modalrs-cli agent_codex_exec_and_stream_live -- --ignored --exact --nocapture
      Result: blocked by external `agpy-remote.setup_codex_auth` 401 from the deployed Codex auth proxy before sandbox exec begins.
      Resources created: sandbox `sb-HihZSzw3CQhsFr9acOdGnd`.
      Cleanup result: test cleanup ran and a final `modalrs agent codex down --cleanup-volume` sweep reported no remaining managed Codex sandboxes.
    - cargo test -p modalrs-cli agent_codex_spawn_and_poll_live -- --ignored --exact --nocapture
      Result: blocked by the same external `agpy-remote.setup_codex_auth` 401 before remote task spawn begins.
      Resources created: sandbox `sb-6GNTvlu6U5GRkB75ZjcoUP`.
      Cleanup result: test cleanup ran and a final `modalrs agent codex down --cleanup-volume` sweep reported no remaining managed Codex sandboxes.

## Interfaces and Dependencies

Add the following CLI-facing types in `crates/modalrs-cli/src/cli.rs`:

- `AgentCommand`
- `AgentSubcommand`
- `CodexCommand`
- `AgentCodexUpArgs`
- `AgentCodexDownArgs`
- `AgentCodexExecArgs`
- `AgentCodexStreamArgs`
- `AgentCodexSpawnArgs`
- `AgentCodexPollArgs`

Add the following ops-facing types and functions in `crates/modalrs-cli/src/ops/agent.rs`:

    pub struct AgentCodexUpInput { ... }
    pub struct AgentCodexDownInput { ... }
    pub struct AgentCodexTaskInput { ... }
    pub struct AgentCodexSpawnInput { ... }
    pub struct AgentCodexPollInput { ... }

    pub async fn codex_up(client: &mut ModalClient, environment: &str, input: AgentCodexUpInput) -> Result<AgentCodexUpResult>
    pub async fn codex_down(client: &mut ModalClient, environment: &str, input: AgentCodexDownInput) -> Result<AgentCodexDownResult>
    pub async fn codex_exec(client: &mut ModalClient, environment: &str, input: AgentCodexTaskInput) -> Result<()>
    pub async fn codex_stream(client: &mut ModalClient, environment: &str, input: AgentCodexTaskInput) -> Result<()>
    pub async fn codex_spawn(client: &mut ModalClient, environment: &str, input: AgentCodexSpawnInput) -> Result<AgentCodexSpawnResult>
    pub async fn codex_poll(client: &mut ModalClient, input: AgentCodexPollInput) -> Result<AgentCodexPollResult>

Keep helper functions private unless they are reused elsewhere. Private helpers should include at least:

- default-image resolution through `modal_rs::agent_images` without implicit builds
- managed volume ensure/create detection
- sandbox tag writing and tag-based sandbox filtering
- Codex auth bootstrap through `agpy-remote.setup_codex_auth`
- asynchronous repo bootstrap dispatch through `agpy-remote.init_repo_from_github`
- remote function lookup/spawn for `agpy-remote.codex_exec`

If the existing public `agent_images` helpers are too awkward for CLI code, the only SDK addition allowed in this first iteration is one narrow non-building lookup helper, for example:

    pub async fn get_agent_image_id(
        client: &mut ModalClient,
        environment: &str,
        kind: AgentImageKind,
    ) -> Result<Option<String>>

This helper must never build.

Do not add a new SDK abstraction for remote tasks in `modal-rs` during this first iteration. The existing function API is sufficient, and a new abstraction would expand the scope beyond the requested CLI feature.

Change note (2026-03-10 / Codex): Initial ExecPlan created from local repository inspection, existing ADRs, and the nearby `agpy` implementation. Updated after confirming that `modal_rs::agent_images` already stores the latest Codex image ID under a stable key, so the plan now prefers repository-owned non-building image lookup over shelling out to `agpy i id --codex`.
