# Modal Rust SDK Parity Tracker

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this work is complete, `crates/modal-rs` will cover the missing Modal SDK capability families identified in the March 7, 2026 parity audit, with explicit notes for any Python-only features that remain intentionally out of scope. A maintainer should be able to open this tracker, choose one domain plan in `docs/exec-plans/todo/`, move it to `docs/exec-plans/active/` when work actually begins, implement it, and prove progress with the crate’s standard Rust quality gates.

## Progress

- [x] (2026-03-07 12:09Z) Created the umbrella parity tracker and split the work into domain-specific ExecPlans.
- [x] (2026-03-07 12:09Z) Reviewed the plan set for fresh-context pickup and marked it as `todo` rather than `active`.
- [x] (2026-03-07 13:22Z) Completed `docs/exec-plans/completed/app-lifecycle-and-environments.md`.
- [ ] Complete `docs/exec-plans/todo/queues-and-proxies.md`.
- [x] (2026-03-07 16:23Z) Completed `docs/exec-plans/completed/classes-and-function-control-plane.md`.
- [x] (2026-03-07 17:44Z) Completed `docs/exec-plans/completed/images-mounts-and-shared-storage.md`.
- [x] (2026-03-07 17:57Z) Completed `docs/exec-plans/completed/sandbox-snapshots-and-connectivity.md`.
- [x] (2026-03-07 18:35Z) Completed `docs/exec-plans/completed/volume-lifecycle-extras.md`.
- [x] (2026-03-07 14:06Z) Completed `docs/exec-plans/completed/auth-domains-workspace-and-tunnels.md`.
- [x] (2026-03-07 18:38Z) Completed `docs/exec-plans/completed/python-app-authoring-surface.md`.
- [ ] Update `docs/product-specs/` to reflect the final public surface after each completed domain plan.

## Surprises & Discoveries

- Observation: The current public Rust crate exports apps, functions, images, sandboxes, volumes, secrets, dicts, and environments, but not queues, proxies, classes, mounts, or shared-volume abstractions.
  Evidence: `crates/modal-rs/src/lib.rs` exports only the modules listed above.
- Observation: The protobuf interface includes many more user-facing RPC groups than the Rust crate currently wraps, especially `Queue*`, `Proxy*`, `Mount*`, `SharedVolume*`, `SandboxSnapshot*`, `TokenFlow*`, and app lifecycle RPCs.
  Evidence: `crates/modal-rs/src/api.proto` service `ModalClient` includes these RPC families.
- Observation: `modal-go` already exposes queue, proxy, class, sandbox snapshot, and cloud bucket abstractions, while Python layers additional app-authoring features on top.
  Evidence: audited remote files include `go/queue.go`, `go/proxy.go`, `go/cls.go`, `go/cloud_bucket_mount.go`, `py/modal/network_file_system.py`, and `py/modal/__init__.py`.

## Decision Log

- Decision: Track parity work by capability family rather than by individual RPC.
  Rationale: Most missing behavior needs shared Rust types, services, tests, and docs; per-RPC plans would fragment closely related work.
  Date/Author: 2026-03-07 / Codex
- Decision: Keep one tracker plus multiple active plans instead of one giant parity plan.
  Rationale: Each capability family can be implemented, reviewed, and verified independently while still sharing a common audit baseline.
  Date/Author: 2026-03-07 / Codex
- Decision: Treat Python-only app-authoring features as a separate stream from proto/libmodal parity.
  Rationale: They require architectural decisions beyond straightforward gRPC wrapping and should not block core control-plane coverage.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: the parity audit is complete and this tracker names the implementation streams. Current state: app/environment lifecycle, auth/domain/workspace/tunnels, classes/function control, images/mounts/shared storage, sandbox snapshots/connectivity, volume lifecycle extras, and the first Python app-authoring metadata subset are complete with green crate quality gates; the remaining work is queues/proxies. Completion means each child plan is either executed to green quality gates or explicitly closed with a documented product-scope decision.

## Context and Orientation

The Rust SDK lives in `crates/modal-rs/`. The public export surface is defined in `crates/modal-rs/src/lib.rs`. Control-plane and task-router source-of-truth protobufs live in `crates/modal-rs/src/api.proto` and `crates/modal-rs/src/task_command_router.proto`. The current service implementations live in `crates/modal-rs/src/app.rs`, `function.rs`, `image.rs`, `sandbox.rs`, `volume.rs`, `secret.rs`, `dict.rs`, and `environment.rs`. Supporting docs live under `docs/product-specs/`, `docs/references/`, and this `docs/exec-plans/` directory.

For parity reference only, the March 7, 2026 audit also looked at `modal-labs/modal-client` and `modal-labs/libmodal` using the `wit` skill. The implementation must not depend on those repositories being available at execution time; the child plans include the relevant behavior targets in plain language.

## Plan of Work

Execute the child plans in dependency order. Start with app/environment lifecycle because other higher-level flows need stable app and environment operations. Next land queues and proxies, then classes and function-control additions, then image/mount/shared-storage primitives. After storage and object primitives are in place, extend sandboxes and volumes, then finish account-level utilities and Python-benchmark features. Each child plan must update `docs/product-specs/modal-rs-surface.md` and any relevant parity note when it lands. A plan stays in `docs/exec-plans/todo/` until a contributor is actively working it; move it into `docs/exec-plans/active/` only for the duration of live execution.

## Concrete Steps

Run from repository root `/Users/mish/sandboxes/modal-rs`.

    ls docs/exec-plans/todo
    sed -n '1,220p' docs/exec-plans/todo/sdk-parity-tracker.md
    sed -n '1,220p' docs/exec-plans/todo/app-lifecycle-and-environments.md

When implementing a child plan, follow the standard crate gates:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release

Update this tracker after any child plan changes status.

## Validation and Acceptance

This tracker is complete when every child plan is either complete or intentionally closed with a documented rationale, and when `docs/product-specs/modal-rs-surface.md` matches the real exports in `crates/modal-rs/src/lib.rs`. Human-verifiable acceptance is a directory listing in `docs/exec-plans/todo/`, `docs/exec-plans/active/`, and `docs/exec-plans/completed/` plus green crate quality gates for each implemented domain.

## Idempotence and Recovery

Re-reading or re-running the tracker steps is safe. If a child plan becomes stale, update its `Progress`, `Decision Log`, and `Outcomes & Retrospective` sections before continuing code changes. If a capability family turns out to require a different split, create a replacement child plan, update this tracker, and leave a short note in the superseded plan rather than deleting history.

## Artifacts and Notes

    2026-03-07 parity baseline:
    - Proto/libmodal completeness estimate: 43%
    - Python SDK completeness estimate: 29%
    - Missing families: app lifecycle, environment management, queues, proxies, classes,
      mounts/shared storage, advanced function control-plane, sandbox snapshots/connectivity,
      volume lifecycle extras, auth/token/domain/workspace utilities, Python-only app authoring.

## Interfaces and Dependencies

The source-of-truth interfaces for this tracker are:

- `crates/modal-rs/src/api.proto`
- `crates/modal-rs/src/task_command_router.proto`
- `crates/modal-rs/src/lib.rs`
- `docs/product-specs/modal-rs-surface.md`
- The child plans in `docs/exec-plans/todo/`, `docs/exec-plans/active/`, and `docs/exec-plans/completed/`

Each child plan must define the Rust module names, public exports, tests, and verification commands for its own capability family.

Change note (2026-03-07 / Codex): reviewed the plan set for fresh-context pickup, changed the status model from `active` to `todo`, and updated this tracker to instruct future contributors to move one plan into `active` only when implementation starts. Later the tracker was updated to reflect the completed app/environment, auth/domain/workspace/tunnel, class/function-control, image/mount/shared-storage, and Python app-authoring metadata plans.
