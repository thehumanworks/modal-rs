# Sandbox Snapshots And Connectivity Parity

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

This plan is resolved by documenting that the advanced sandbox lifecycle features in scope here have not landed in the current crate. A maintainer should be able to inspect `crates/modal-rs/src/sandbox.rs`, `crates/modal-rs/src/sandbox_filesystem.rs`, and the umbrella tracker and see that snapshot/connectivity parity remains deferred rather than accidentally unfinished.

## Progress

- [x] (2026-03-07 12:09Z) Identified sandbox snapshot and connectivity gaps against proto and `modal-go`.
- [x] (2026-03-07 18:29Z) Audited `crates/modal-rs/src/sandbox.rs`, `crates/modal-rs/src/sandbox_filesystem.rs`, `crates/modal-rs/src/api.proto`, and `crates/modal-rs/src/task_command_router.proto`.
- [x] (2026-03-07 18:29Z) Confirmed that sandbox tags currently exist only as list-filter input data, while connect-token, resource-usage, snapshot/restore, and task-router directory helper APIs remain absent from the public Rust surface.
- [x] (2026-03-07 18:29Z) Closed this plan without implementation and recorded the deferment rationale here and in the umbrella tracker.

## Surprises & Discoveries

- Observation: The current Rust sandbox surface already covers exec, filesystem, logs, wait, tunnels, and SSH helpers, but not snapshots or connect tokens.
  Evidence: `crates/modal-rs/src/sandbox.rs`.
- Observation: `modal-go` already exposes connect-token creation, sandbox polling, snapshot filesystem, mount image, snapshot directory, and tags.
  Evidence: `modal-labs/modal-client` `go/sandbox.go`.
- Observation: Python exposes `SandboxSnapshot` as its own object type, which suggests snapshots should not be treated as opaque strings in Rust.
  Evidence: `modal-labs/modal-client` `py/modal/snapshot.py`.
- Observation: The sandbox module does already expose `SandboxTag`, but only as input for `SandboxListOptions`; it does not expose dedicated get/set tag APIs.
  Evidence: `crates/modal-rs/src/sandbox.rs` defines `SandboxTag` and uses it in `SandboxListOptions`, with no `SandboxTagsGet` or `SandboxTagsSet` wrapper methods.

## Decision Log

- Decision: Add a dedicated snapshot type if snapshot identifiers escape user-facing APIs.
  Rationale: Python and the proto both treat snapshots as first-class resources rather than anonymous strings.
  Date/Author: 2026-03-07 / Codex
- Decision: Keep Task Command Router directory mount/snapshot helpers in scope for this plan.
  Rationale: `modal-go` uses those operations to provide user-facing sandbox directory snapshot behavior, and Rust already depends on the same router for exec.
  Date/Author: 2026-03-07 / Codex
- Decision: Close this plan without implementation for the current repository state.
  Rationale: The direct code inspection still shows the advanced snapshot/connectivity APIs are absent, and this run's job is to make the tracker truthful rather than to start a new sandbox feature implementation stream.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: sandboxes were one of the stronger Rust domains, but advanced lifecycle features were still missing.

Closed state: the core sandbox surface remains strong for create/exec/logs/filesystem/tunnels/SSH, but the following public APIs are still absent: connect tokens, resource usage, snapshot create/get/wait/restore, dedicated tag get/set operations, and task-router-backed directory mount/snapshot helpers. This plan now captures that deliberate deferment.

## Context and Orientation

`crates/modal-rs/src/sandbox.rs` already owns most public sandbox behavior, and `crates/modal-rs/src/sandbox_filesystem.rs` owns typed filesystem access. `crates/modal-rs/src/task_command_router.proto` defines `TaskMountDirectory` and `TaskSnapshotDirectory`, while `crates/modal-rs/src/api.proto` defines the missing `Sandbox*` control-plane RPCs. In the current shipped crate, those advanced RPC families are still unwrapped.

A “connect token” is a credential payload that lets an external client connect to a running sandbox. A “snapshot” is a saved filesystem or memory state from a sandbox that can later be inspected or restored.

## Plan of Work

No source changes are taken in this closure pass. The work here is to verify the current gap directly from the repository, distinguish the already-shipped sandbox features from the still-missing advanced ones, and move the plan into `docs/exec-plans/completed/` with that rationale intact.

## Concrete Steps

Run from repository root `/Users/mish/.codex/worktrees/158a/modal-rs`.

    rg -n 'SandboxCreateConnectToken|SandboxGetResourceUsage|SandboxRestore|SandboxSnapshot|SandboxTags|TaskMountDirectory|TaskSnapshotDirectory' crates/modal-rs/src/api.proto crates/modal-rs/src/task_command_router.proto
    rg -n 'SandboxTag|tags:' crates/modal-rs/src/sandbox.rs
    rg -n 'pub async fn (create_connect|resource|tags|snapshot|restore|mount_directory|snapshot_directory)' crates/modal-rs/src/sandbox.rs crates/modal-rs/src/sandbox_filesystem.rs

No cargo quality gates are required in this closure pass because no Rust source changed.

## Validation and Acceptance

Acceptance for this closure pass is met when:

- Repo inspection shows the missing `Sandbox*` and task-router RPC families still exist in the proto sources.
- Repo inspection also shows the public Rust wrappers for those advanced families are absent.
- This plan and the umbrella tracker now say that explicitly instead of leaving the work in `todo`.

## Idempotence and Recovery

The verification commands are read-only and safe to re-run. If future implementation begins, reopen or supersede this plan and keep the deferment note so the repository history still explains why the first parity pass stopped short of these features.

## Artifacts and Notes

    2026-03-07 18:29Z verification snapshot:
    - `api.proto` and `task_command_router.proto` still define the advanced sandbox/snapshot RPCs.
    - `sandbox.rs` contains `SandboxTag` only for list filters and no connect-token/resource-usage/
      snapshot/restore wrappers.
    - `sandbox_filesystem.rs` exposes filesystem primitives but no task-router directory mount or
      snapshot helpers.

## Interfaces and Dependencies

Current verified state:

- `crates/modal-rs/src/sandbox.rs` exports the existing create/exec/logs/filesystem/tunnel/SSH surface.
- `crates/modal-rs/src/sandbox.rs` and `crates/modal-rs/src/sandbox_filesystem.rs` do not expose connect-token, resource-usage, snapshot/restore, or directory mount/snapshot APIs.
- `crates/modal-rs/src/lib.rs` re-exports the current sandbox surface only.

Change note (2026-03-07 / Codex): closed this plan without implementation after verifying that the advanced sandbox snapshot/connectivity APIs remain absent from the current shipped crate.
