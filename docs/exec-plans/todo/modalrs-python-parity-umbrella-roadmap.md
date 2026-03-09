# modal-rs Python Parity Closing Roadmap (Proto-Bounded)

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this roadmap is executed, `modal-rs` (SDK) and `modalrs` (CLI) should be as close as possible to Python `modal` behavior while staying within what the current protobuf service surface can support. A maintainer should be able to compare `modal --help` and `modalrs --help`, compare Python module families (`py/modal/*.py`) and Rust module exports (`crates/modal-rs/src/lib.rs`), and see a bounded, explicit plan for every remaining gap.

This roadmap is intentionally proto-bounded. Features that are purely Python-runtime introspection workflows are tracked as explicit non-goals unless a Rust-native equivalent is defined.

## Progress

- [x] (2026-03-09 12:40Z) Collected Python CLI surface from live `modal --help` plus subcommand help output.
- [x] (2026-03-09 12:40Z) Collected current Rust CLI surface from `cargo run -p modalrs-cli -- --help` plus subcommand help output.
- [x] (2026-03-09 12:40Z) Audited protobuf RPC inventory from `crates/modal-rs/src/api.proto`.
- [x] (2026-03-09 12:40Z) Audited Python-side implementation constraints via `modal-labs/modal-client` (`entry_point.py`, `run.py`, `shell.py`, `import_refs.py`, `launch.py`).
- [ ] Land the new SDK parity plans for authoring/map and container/cluster wrappers.
- [ ] Land the new CLI parity plans for run/deploy/serve/launch plus missing command families.
- [ ] Complete pre-existing parity plans already in `todo` for image, storage/NFS/sandbox-files, and top-level shell workflows.
- [ ] Re-run command-surface parity check and update `docs/product-specs/modal-rs-surface.md` and docs indexes.

## Surprises & Discoveries

- Observation: The Python top-level CLI includes major workflows not yet present in `modalrs` (`deploy`, `serve`, `run`, top-level `shell`, `launch`, `dashboard`, `container`, `dict`, and hidden `nfs`), while `modalrs` is currently focused on operator subcommands.
  Evidence: live command outputs from `modal --help` and `cargo run -p modalrs-cli -- --help`.
- Observation: The current protobuf includes enough transport primitives for several missing capabilities (`ContainerExec`, `ContainerStop`, `TaskList`, `ClusterList`, `ClusterGet`, `FunctionCreate`, `FunctionPrecreate`, `MapStartOrContinue`, `MapAwait`), so these are implementation gaps rather than protocol blockers.
  Evidence: `crates/modal-rs/src/api.proto` RPC definitions.
- Observation: Python `run`/`deploy`/`serve` and function-ref shell modes rely on local Python module import/discovery and dynamic signature inspection, which are not protobuf concerns.
  Evidence: `modal-labs/modal-client` `py/modal/cli/import_refs.py` and `py/modal/cli/run.py`.
- Observation: Python `dashboard` uses `WorkspaceDashboardUrlGet`, which is not present in this repository’s protobuf contract.
  Evidence: `py/modal/cli/dashboard.py` references `WorkspaceDashboardUrlRequest`; `crates/modal-rs/src/api.proto` has no `WorkspaceDashboardUrlGet` RPC.
- Observation: Existing plans already cover critical parity streams for image, storage/NFS/sandbox files, and shell launch/attach behaviors, so this roadmap should layer on top of them instead of duplicating their scope.
  Evidence: `docs/exec-plans/todo/modalrs-image-sdk-and-cli-parity.md`, `docs/exec-plans/todo/modalrs-storage-and-sandbox-file-management.md`, and `docs/exec-plans/todo/modalrs-shell-flow.md`.

## Decision Log

- Decision: Keep this document as an umbrella parity map and split implementation into multiple independent ExecPlans.
  Rationale: Smaller plans are restartable, reviewable, and can be executed in parallel.
  Date/Author: 2026-03-09 / Codex
- Decision: Treat Python-runtime-only behavior as an explicit boundary unless a Rust-native equivalent is designed.
  Rationale: The user asked for parity within protobuf limits; Python runtime import machinery is outside that limit.
  Date/Author: 2026-03-09 / Codex
- Decision: Preserve existing `todo` plans for image/storage/shell and add only the missing tracks.
  Rationale: Those plans already have detailed parity analysis and should not be re-authored.
  Date/Author: 2026-03-09 / Codex
- Decision: Require final parity acceptance via command-matrix diff plus live integration coverage for runtime paths.
  Rationale: Build/test/lint alone cannot prove behavioral parity for shell, container exec, and deployment flows.
  Date/Author: 2026-03-09 / Codex

## Outcomes & Retrospective

Initial state: parity work existed but was fragmented, with some large missing tracks not yet captured as first-class ExecPlans (notably Rust-native authoring/run-deploy-serve and container/cluster surfaces).

Target completed state: every remaining parity stream has a concrete ExecPlan with scope, validation, dependencies, and explicit non-goals; no “unknown” parity gap remains. This umbrella should then move to `completed/` once all child plans are either completed or intentionally closed with documented rationale.

## Context and Orientation

Python reference surface:

    modal-labs/modal-client
    - py/modal/cli/entry_point.py
    - py/modal/cli/run.py
    - py/modal/cli/shell.py
    - py/modal/cli/launch.py
    - py/modal/cli/container.py
    - py/modal/cli/dict.py
    - py/modal/cli/volume.py
    - py/modal/cli/network_file_system.py
    - py/modal/app.py
    - py/modal/_functions.py
    - py/modal/parallel_map.py

Rust current surface:

    crates/modal-rs/src/lib.rs
    crates/modal-rs/src/function.rs
    crates/modal-rs/src/sandbox.rs
    crates/modalrs-cli/src/cli.rs
    crates/modalrs-cli/src/ops/mod.rs

Protocol source of truth:

    crates/modal-rs/src/api.proto
    crates/modal-rs/src/task_command_router.proto

Existing active parity plans already in repo:

    docs/exec-plans/todo/modalrs-image-sdk-and-cli-parity.md
    docs/exec-plans/todo/modalrs-storage-and-sandbox-file-management.md
    docs/exec-plans/todo/modalrs-shell-flow.md

New plans added by this roadmap:

    docs/exec-plans/todo/modalrs-sdk-function-authoring-and-map-parity.md
    docs/exec-plans/completed/modalrs-sdk-container-and-cluster-surface.md
    docs/exec-plans/todo/modalrs-cli-run-deploy-serve-launch-parity.md
    docs/exec-plans/todo/modalrs-cli-command-surface-parity.md

## Plan of Work

First, execute SDK-enabling plans so CLI parity does not need raw protobuf calls. That means landing typed authoring/map APIs and typed container/cluster APIs in `modal-rs`.

Second, execute CLI parity plans in two streams. One stream handles Python workflow commands (`run`, `deploy`, `serve`, `launch`, `dashboard`, `setup`) with explicit Rust-native boundaries. The second stream closes remaining operator command gaps (`dict`, `container`, app rollback/dashboard, optional hidden cluster parity).

Third, complete pre-existing image/storage/shell plans and then run a consolidated parity validation sweep comparing top-level and major subcommand surfaces.

## Concrete Steps

Run all commands from `/Users/mish/sandboxes/modal-rs`.

Baseline evidence refresh:

    modal --help
    modal shell --help
    modal run --help
    modal deploy --help
    modal serve --help
    modal launch --help
    modal container --help
    modal dict --help
    modal nfs --help
    cargo run -p modalrs-cli -- --help
    cargo run -p modalrs-cli -- app --help
    cargo run -p modalrs-cli -- sandbox --help
    cargo run -p modalrs-cli -- queue --help
    cargo run -p modalrs-cli -- volume --help
    cargo run -p modalrs-cli -- token --help
    rg -n "^\s*rpc\s+" crates/modal-rs/src/api.proto

Child-plan execution order (recommended, can overlap where noted):

    1) modalrs-sdk-function-authoring-and-map-parity.md
    2) modalrs-sdk-container-and-cluster-surface.md
    3) modalrs-image-sdk-and-cli-parity.md (existing)
    4) modalrs-storage-and-sandbox-file-management.md (existing)
    5) modalrs-shell-flow.md (existing; depends on 3 and partly on 4)
    6) modalrs-cli-run-deploy-serve-launch-parity.md (depends on 1, 3, and 5)
    7) modalrs-cli-command-surface-parity.md (depends on 2; can run in parallel with 6 otherwise)

Final verification sweep:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release
    cargo clippy -p modalrs-cli -- -D warnings
    cargo test -p modalrs-cli
    cargo build -p modalrs-cli --release

## Validation and Acceptance

This roadmap is complete when:

- every plan listed in `Interfaces and Dependencies` is either completed or explicitly closed with rationale,
- `modalrs --help` and major subcommands reflect the planned parity additions,
- SDK exports in `crates/modal-rs/src/lib.rs` include the new typed surfaces called for by child plans,
- each runtime-changing plan reports live integration validation (automated ignored test or manual smoke) with created-resource cleanup results.

Acceptance is behavioral, not only structural: new commands must produce expected outcomes against real Modal resources where applicable.

## Idempotence and Recovery

This umbrella plan is idempotent: rerunning parity diff commands and status checks is safe. If a child plan changes scope, update this roadmap’s dependency list and status checkboxes immediately so a fresh agent can restart without reading prior chat context.

If any child plan is abandoned, record the reason and whether the gap is protocol-limited or product-policy-limited. Do not silently drop a parity target.

## Artifacts and Notes

Command-surface diff snapshot at plan creation:

    Python-only top-level commands not yet in modalrs:
    - deploy
    - serve
    - run
    - shell (top-level form)
    - launch
    - dashboard
    - setup
    - container
    - dict
    - nfs (CLI family missing; covered by existing storage plan)
    - billing / changelog / hidden cluster

Protocol capability snapshot:

    Present and unwrapped or underused:
    - FunctionCreate / FunctionPrecreate
    - MapStartOrContinue / MapAwait / MapCheckInputs
    - TaskList
    - ContainerExec / ContainerStop
    - ClusterList / ClusterGet

Protocol limitation snapshot:

    Missing in current proto contract:
    - WorkspaceDashboardUrlGet (used by Python dashboard command)

## Interfaces and Dependencies

Primary parity plan set:

- `docs/exec-plans/todo/modalrs-sdk-function-authoring-and-map-parity.md` (new)
- `docs/exec-plans/completed/modalrs-sdk-container-and-cluster-surface.md` (completed)
- `docs/exec-plans/todo/modalrs-image-sdk-and-cli-parity.md` (existing)
- `docs/exec-plans/todo/modalrs-storage-and-sandbox-file-management.md` (existing)
- `docs/exec-plans/todo/modalrs-shell-flow.md` (existing)
- `docs/exec-plans/todo/modalrs-cli-run-deploy-serve-launch-parity.md` (new)
- `docs/exec-plans/todo/modalrs-cli-command-surface-parity.md` (new)

Dependency summary:

- `modalrs-shell-flow.md` depends on image parity for recipe/build support.
- `modalrs-cli-run-deploy-serve-launch-parity.md` depends on SDK authoring/map plus image/shell readiness.
- `modalrs-cli-command-surface-parity.md` depends on SDK container/cluster wrappers for container and cluster commands.
- All other listed plans should remain independently executable.

Change note (2026-03-09 / Codex): Created new proto-bounded umbrella roadmap and linked the complete child-plan set required to close remaining Python parity gaps across SDK and CLI surfaces.
