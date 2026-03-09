# modalrs CLI Run / Deploy / Serve / Launch Parity

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this plan lands, `modalrs` should close the biggest top-level CLI parity gaps versus Python `modal`: `run`, `deploy`, `serve`, and `launch` (plus practical `dashboard` and `setup` top-level affordances), implemented in a Rust-native way using SDK APIs and without embedding raw protobuf calls in CLI handlers.

The target is near-parity behavior, not Python-reflection parity. `modalrs` should provide equivalent user outcomes for Rust-native app definitions and built-in launch recipes.

## Progress

- [x] (2026-03-09 13:15Z) Captured current Python command behavior from `modal --help`, `modal run --help`, `modal deploy --help`, `modal serve --help`, and `modal launch --help`.
- [x] (2026-03-09 13:15Z) Captured current `modalrs` command behavior from `cargo run -p modalrs-cli -- --help`.
- [x] (2026-03-09 13:15Z) Audited Python implementation details for run/deploy/serve/launch and import refs (`py/modal/cli/run.py`, `import_refs.py`, `launch.py`).
- [ ] Add top-level `run`, `deploy`, `serve`, `launch`, `dashboard`, and `setup` command branches in `modalrs-cli`.
- [ ] Implement Rust-native app-ref loading and command execution pipeline for run/deploy/serve.
- [ ] Implement `launch jupyter` and `launch vscode` workflows with Rust-owned recipes.
- [ ] Reuse existing/parallel parity plans for image build and shell/exec integration instead of duplicating logic.
- [ ] Add parser tests, offline ops tests, and ignored live integration tests for each new command family.
- [ ] Update docs and AGENTS notes with command contracts and explicit boundaries.

## Surprises & Discoveries

- Observation: Python `run`/`deploy`/`serve` rely on dynamic Python import and runtime signature inspection.
  Evidence: `modal-labs/modal-client` `py/modal/cli/import_refs.py` and `py/modal/cli/run.py`.
- Observation: Python `launch` is implemented by loading Python program files (`run_jupyter.py`, `vscode.py`) that define app functions and local entrypoints.
  Evidence: `py/modal/cli/launch.py` and `py/modal/cli/programs/*.py`.
- Observation: Existing `modalrs` command tree does not include any of these top-level workflows yet.
  Evidence: `cargo run -p modalrs-cli -- --help`.
- Observation: Rust already has key building blocks for launch-like flows (images, sandboxes, tunnels, volumes, queues) but lacks a cohesive top-level orchestration command.
  Evidence: `crates/modal-rs/src/lib.rs` exports and existing `modalrs` `sandbox`/`queue` commands.
- Observation: Workspace dashboard exact-parity call path uses a Python-side RPC not present in the current local protobuf.
  Evidence: `py/modal/cli/dashboard.py` uses `WorkspaceDashboardUrlGet`; `crates/modal-rs/src/api.proto` lacks this RPC.

## Decision Log

- Decision: Use a Rust-native app reference format for `run`/`deploy`/`serve` rather than parsing Python `module.py::symbol`.
  Rationale: Python ref parsing depends on Python runtime/module inspection and is not a protobuf concern.
  Date/Author: 2026-03-09 / Codex
- Decision: Keep `launch jupyter`/`launch vscode` as explicit built-in recipes implemented in Rust ops.
  Rationale: Mirrors Python user outcomes while avoiding Python program-loader dependency.
  Date/Author: 2026-03-09 / Codex
- Decision: Depend on shared SDK parity work (authoring/map and image/shell plans) instead of embedding temporary raw-proto or shellout bridges.
  Rationale: Maintains long-term code quality and consistent architecture.
  Date/Author: 2026-03-09 / Codex
- Decision: Provide a best-effort `dashboard` command by object ID URL when workspace dashboard URL RPC is unavailable.
  Rationale: Preserves useful functionality while documenting protocol-bound limitation.
  Date/Author: 2026-03-09 / Codex

## Outcomes & Retrospective

Initial state: `modalrs` is strong for operator subcommands but lacks Python-style top-level execution and launch workflows.

Target state: `modalrs` exposes top-level run/deploy/serve/launch workflows with tested Rust-native behavior, plus documented differences from Python runtime-introspection semantics.

Final retrospective should include a command-by-command parity table and any intentionally deferred subfeatures.

## Context and Orientation

Primary local files:

    crates/modalrs-cli/src/cli.rs
    crates/modalrs-cli/src/ops/mod.rs
    crates/modalrs-cli/src/ops/shell.rs
    crates/modalrs-cli/src/context.rs
    crates/modal-rs/src/lib.rs

Upstream references:

    modal-labs/modal-client
    - py/modal/cli/entry_point.py
    - py/modal/cli/run.py
    - py/modal/cli/import_refs.py
    - py/modal/cli/launch.py
    - py/modal/cli/programs/run_jupyter.py
    - py/modal/cli/programs/vscode.py

Existing plan dependencies to reuse:

    docs/exec-plans/todo/modalrs-sdk-function-authoring-and-map-parity.md
    docs/exec-plans/todo/modalrs-image-sdk-and-cli-parity.md
    docs/exec-plans/todo/modalrs-shell-flow.md

Terminology:

- “App reference” is the identifier `modalrs` uses to load an app/function definition.
- “Serve” means deploying/refreshing web endpoint app state with local file watch/reload behavior.

## Plan of Work

First, extend CLI definitions in `cli.rs` with top-level subcommands for `run`, `deploy`, `serve`, `launch`, `dashboard`, and `setup`. Keep parsing-only concerns in `cli.rs`; move logic into dedicated ops modules (`ops/run.rs`, `ops/deploy.rs`, `ops/serve.rs`, `ops/launch.rs`).

Second, implement a Rust-native app reference loader and runnable resolver in ops. This loader should map a local Rust app definition format into typed SDK authoring objects produced by the SDK parity plan. Do not parse Python source files in this plan.

Third, implement command logic:

- `run`: resolve target function/local entrypoint and execute with typed args.
- `deploy`: publish/deploy named app.
- `serve`: run a hot-reload loop suitable for web endpoints (within Rust app-reference model).
- `launch jupyter|vscode`: run built-in recipes that construct images and sandboxes, then open tunnel URLs.
- `dashboard`: open `https://modal.com/id/<id>` when object ID is provided; if no ID and no workspace URL RPC exists, print documented fallback guidance.
- `setup`: onboarding alias that routes to token workflow and config checks.

Finally, add robust tests and integration validation, then update docs with explicit behavior and boundaries.

## Concrete Steps

Run all commands from `/Users/mish/sandboxes/modal-rs`.

Current surface verification:

    cargo run -p modalrs-cli -- --help
    modal --help
    modal run --help
    modal deploy --help
    modal serve --help
    modal launch --help

Source inspection:

    sed -n '1,360p' crates/modalrs-cli/src/cli.rs
    sed -n '1,360p' crates/modalrs-cli/src/ops/mod.rs
    wit sed -n '1,320p' modal-labs/modal-client py/modal/cli/entry_point.py
    wit sed -n '1,360p' modal-labs/modal-client py/modal/cli/run.py
    wit sed -n '1,320p' modal-labs/modal-client py/modal/cli/launch.py

Suggested integration test commands:

    cargo test -p modalrs-cli run_command_live_roundtrip -- --ignored --exact
    cargo test -p modalrs-cli deploy_command_live_roundtrip -- --ignored --exact
    cargo test -p modalrs-cli serve_command_live_roundtrip -- --ignored --exact
    cargo test -p modalrs-cli launch_jupyter_live_roundtrip -- --ignored --exact
    cargo test -p modalrs-cli launch_vscode_live_roundtrip -- --ignored --exact

Verification gates:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release
    cargo clippy -p modalrs-cli -- -D warnings
    cargo test -p modalrs-cli
    cargo build -p modalrs-cli --release

## Validation and Acceptance

Acceptance is met when:

- top-level `modalrs` includes `run`, `deploy`, `serve`, and `launch`,
- launch recipes produce usable URLs for Jupyter/VS Code workflows,
- run/deploy/serve execute through Rust-native app references and typed SDK surfaces,
- behavior differences from Python ref-introspection are explicitly documented,
- integration validation proves runtime workflows and cleanup.

Final reporting must include mode (automated/manual), command list, observed result, created resources, and cleanup result for each runtime path.

## Idempotence and Recovery

Keep command additions additive. Existing `modalrs sandbox ...` workflows must continue to work while top-level commands are introduced.

Serve/launch tests must isolate resources with unique names and terminate apps/sandboxes in cleanup paths. If any launch path leaves running resources, record IDs and cleanup attempts before retrying.

If SDK authoring dependencies are not ready, split this plan’s progress into completed parser/command skeleton work versus pending runtime wiring; do not backslide into raw protobuf calls in CLI code.

## Artifacts and Notes

Python runtime boundary evidence:

    `py/modal/cli/import_refs.py` imports Python modules and inspects Python objects to infer runnable targets.
    `py/modal/cli/run.py` synthesizes CLI options from Python function signatures and type hints.

Protocol-bound dashboard limitation:

    `py/modal/cli/dashboard.py` references `WorkspaceDashboardUrlGet` path, not available in `crates/modal-rs/src/api.proto`.

Current local gap snapshot:

    `modalrs` top-level commands currently include:
    - app, sandbox, queue, volume, secret, environment, profile, config, token, tui

    Missing top-level parity families for this plan:
    - run
    - deploy
    - serve
    - launch
    - dashboard
    - setup

## Interfaces and Dependencies

Expected files:

- `crates/modalrs-cli/src/cli.rs`
- `crates/modalrs-cli/src/ops/mod.rs` (or split modules under `ops/`)
- `crates/modalrs-cli/src/ops/run.rs` (new)
- `crates/modalrs-cli/src/ops/deploy.rs` (new)
- `crates/modalrs-cli/src/ops/serve.rs` (new)
- `crates/modalrs-cli/src/ops/launch.rs` (new)
- test files under `crates/modalrs-cli/tests/`
- docs updates under `docs/product-specs/` and `docs/architecture/`

Dependencies:

- Hard dependency: `docs/exec-plans/todo/modalrs-sdk-function-authoring-and-map-parity.md`
- Hard dependency: `docs/exec-plans/todo/modalrs-image-sdk-and-cli-parity.md`
- Hard dependency: `docs/exec-plans/todo/modalrs-shell-flow.md`
- Optional dependency for richer launch file/storage UX: `docs/exec-plans/todo/modalrs-storage-and-sandbox-file-management.md`

Explicit non-goals:

- Parsing/executing Python module refs (`module.py::func`) in Rust CLI.
- Python type-hint-driven dynamic CLI argument generation.

Change note (2026-03-09 / Codex): Created this ExecPlan for top-level CLI parity workflows (`run`/`deploy`/`serve`/`launch`) with explicit Rust-native boundaries and dependency links to SDK/image/shell parity plans.
