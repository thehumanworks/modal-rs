# Modal Rust SDK Parity Tracker

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this closure pass, the umbrella tracker is a truthful record of what `modal-rs` actually ships today and what remains intentionally deferred. A maintainer should be able to inspect the completed child plans, [the surface snapshot](../../product-specs/modal-rs-surface.md), and `crates/modal-rs/src/lib.rs` and see one consistent story: shipped domains are marked complete, deferred domains are explicitly closed with rationale, and no unfinished parity work is being silently implied by this tracker.

## Progress

- [x] (2026-03-07 12:09Z) Created the umbrella parity tracker and split the work into domain-specific ExecPlans.
- [x] (2026-03-07 12:09Z) Reviewed the plan set for fresh-context pickup and marked it as `todo` rather than `active`.
- [x] (2026-03-07 18:29Z) Moved this tracker from `docs/exec-plans/todo/` to `docs/exec-plans/active/` to begin the final truth-maintenance pass.
- [x] (2026-03-07 18:29Z) Read the `todo`, `active`, and `completed` ExecPlan directories plus `docs/product-specs/modal-rs-surface.md` and `crates/modal-rs/src/lib.rs` before editing.
- [x] (2026-03-07 13:22Z) Completed `docs/exec-plans/completed/app-lifecycle-and-environments.md`.
- [x] (2026-03-07 16:23Z) Completed `docs/exec-plans/completed/classes-and-function-control-plane.md`.
- [x] (2026-03-07 17:44Z) Completed `docs/exec-plans/completed/images-mounts-and-shared-storage.md`.
- [x] (2026-03-07 14:06Z) Completed `docs/exec-plans/completed/auth-domains-workspace-and-tunnels.md`.
- [x] (2026-03-07 18:29Z) Audited the remaining child plans against the current exported namespaces in `crates/modal-rs/src/client.rs`, the public re-exports in `crates/modal-rs/src/lib.rs`, and the implementation files under `crates/modal-rs/src/`.
- [x] (2026-03-07 18:29Z) Closed `queues-and-proxies.md`, `sandbox-snapshots-and-connectivity.md`, `volume-lifecycle-extras.md`, and `python-app-authoring-surface.md` without implementation after confirming that those families remain absent from the current public surface or are intentionally outside the current crate scope.
- [x] (2026-03-07 18:29Z) Updated `docs/product-specs/modal-rs-surface.md` to account for exported helper types that were missing from the snapshot.
- [x] (2026-03-07 18:29Z) Moved this tracker and the four resolved child plans into `docs/exec-plans/completed/`.

## Surprises & Discoveries

- Observation: Earlier tracker text was stale after the completed child plans landed; the crate now exports auth, domains, classes, mounts, network file systems, tunnels, and workspace utilities in addition to the original core domains.
  Evidence: `crates/modal-rs/src/lib.rs` and `crates/modal-rs/src/client.rs` now export and namespace those domains.
- Observation: The remaining proto-facing parity gaps are still real, but they are concentrated in four areas: queue/proxy objects, advanced sandbox snapshot/connectivity flows, a small set of volume lifecycle RPCs, and the separate Python-style app-authoring stream.
  Evidence: `crates/modal-rs/src/lib.rs` lacks queue/proxy exports, `crates/modal-rs/src/client.rs` lacks `queues()` / `proxies()`, `crates/modal-rs/src/volume.rs` has no commit/reload/rename methods, and `crates/modal-rs/src/sandbox.rs` has no connect-token/resource-usage/snapshot APIs.
- Observation: The surface snapshot was directionally correct but omitted some current helper exports such as agent image builders and sandbox filesystem/file types.
  Evidence: `docs/product-specs/modal-rs-surface.md` did not mention `AgentImageBuilder`, `AgentImageKind`, `BaseImageOptions`, `SandboxFilesystem`, `SandboxFile`, or `FileDescriptor`, all of which are publicly re-exported from `crates/modal-rs/src/lib.rs`.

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
- Decision: Resolve the umbrella tracker by explicitly closing the remaining child plans instead of leaving them in `todo`.
  Rationale: This run was requested as a coordination-and-truth-maintenance pass. The direct repo evidence shows those families are still absent from the shipped surface, so the honest outcome is to record the deferment rather than imply that implementation is still actively underway under this tracker.
  Date/Author: 2026-03-07 / Codex
- Decision: Treat repo-state inspection as the only required verification for this pass.
  Rationale: No Rust source changed in this run; the work is limited to plan/doc reconciliation, so cargo quality gates would not verify anything beyond unchanged code.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: the parity audit had already produced one umbrella tracker plus multiple domain plans, but the tracker still described several unfinished families as active future work.

Completed state: app/environment lifecycle, auth/domain/workspace/tunnels, classes/function control, and images/mounts/shared storage remain implemented and previously verified with green cargo gates. The remaining families are now recorded as intentionally deferred: queues/proxies are absent, advanced sandbox snapshot/connectivity APIs are absent, volume commit/reload/rename are absent, and Python app authoring remains outside the current control-plane SDK scope. The surface snapshot now matches the current exported helper types in `lib.rs`.

This tracker is therefore complete as a truth-maintenance artifact for the current repository state. It does not claim full proto or Python parity; it records exactly which parity streams shipped and which were closed without implementation.

## Context and Orientation

The Rust SDK lives in `crates/modal-rs/`. The public export surface is defined in `crates/modal-rs/src/lib.rs`, while the user-facing service namespaces live on `ModalClient` in `crates/modal-rs/src/client.rs`. Control-plane and task-router protobuf source of truth live in `crates/modal-rs/src/api.proto` and `crates/modal-rs/src/task_command_router.proto`. Supporting docs live under `docs/product-specs/` and this `docs/exec-plans/` directory.

For this final pass, the key question is not "what could the proto support?" but "what does the repository actually export today?" The answer is determined directly from `lib.rs`, `client.rs`, the existing implementation files, and the plan directories. That is why this pass closes the remaining child plans by evidence rather than by aspiration.

## Plan of Work

Audit each remaining child plan against the shipped crate surface. If a plan's APIs are present and verified, keep it completed as implemented. If the APIs are absent or the plan belongs outside the current crate scope, update the plan to say so explicitly, move it to `docs/exec-plans/completed/`, and record the rationale in this tracker. Update `docs/product-specs/modal-rs-surface.md` only when inspection of `lib.rs` reveals a concrete mismatch with the actual exports.

## Concrete Steps

Run from repository root `/Users/mish/.codex/worktrees/158a/modal-rs`.

    find docs/exec-plans/todo -maxdepth 1 -type f | sort
    find docs/exec-plans/active -maxdepth 1 -type f | sort
    find docs/exec-plans/completed -maxdepth 1 -type f | sort
    sed -n '1,260p' docs/product-specs/modal-rs-surface.md
    sed -n '1,260p' crates/modal-rs/src/lib.rs
    sed -n '180,320p' crates/modal-rs/src/client.rs
    rg -n 'VolumeCommit|VolumeReload|VolumeRename' crates/modal-rs/src/api.proto crates/modal-rs/src/volume.rs
    rg -n 'SandboxCreateConnectToken|SandboxGetResourceUsage|SandboxRestore|SandboxSnapshot|SandboxTagsGet|SandboxTagsSet|TaskMountDirectory|TaskSnapshotDirectory' crates/modal-rs/src/api.proto crates/modal-rs/src/task_command_router.proto crates/modal-rs/src/sandbox.rs crates/modal-rs/src/sandbox_filesystem.rs
    rg -n 'pub mod (queue|proxy)|pub use .*Queue|pub use .*Proxy|queues\\(|proxies\\(' crates/modal-rs/src/lib.rs crates/modal-rs/src/client.rs

Because this run only updates plan/doc truth, no cargo verification commands are required unless a code file changes.

## Validation and Acceptance

This tracker is complete when every child plan is either implemented or intentionally closed with a documented rationale, and when `docs/product-specs/modal-rs-surface.md` matches the real exports in `crates/modal-rs/src/lib.rs`.

Human-verifiable acceptance for this run is:

- `docs/exec-plans/todo/` contains no unresolved child plan from this tracker.
- `docs/exec-plans/active/` no longer contains `sdk-parity-tracker.md`.
- `docs/exec-plans/completed/` contains this tracker plus all resolved child plans.
- `docs/product-specs/modal-rs-surface.md` no longer omits the exported helper types found in `crates/modal-rs/src/lib.rs`.
- Repo-state inspection shows no queue/proxy namespaces, no volume commit/reload/rename methods, and no sandbox connect-token/resource-usage/snapshot APIs.

## Idempotence and Recovery

Re-reading or re-running the tracker steps is safe. If a future contributor implements one of the deferred families, they should either reopen the relevant completed plan or create a new child plan that supersedes it, then update this tracker and the surface snapshot in the same change. Do not silently delete the closure rationale; preserve the history of why the plan was closed in this pass.

## Artifacts and Notes

    2026-03-07 18:29Z repo-state verification:
    - `crates/modal-rs/src/client.rs` namespaces apps/auth/domains/images/cloud_bucket_mount/
      mounts/network_file_systems/secrets/dicts/functions/classes/environments/tunnels/
      volumes/workspaces, with no queue or proxy namespace.
    - `crates/modal-rs/src/lib.rs` re-exports `AgentImageBuilder`, `AgentImageKind`,
      `BaseImageOptions`, `SandboxFilesystem`, `SandboxFile`, and `FileDescriptor`.
    - `crates/modal-rs/src/volume.rs` has no commit/reload/rename methods even though
      `crates/modal-rs/src/api.proto` defines those RPCs.
    - `crates/modal-rs/src/sandbox.rs` includes tag structs for list filtering, but no
      connect-token, resource-usage, snapshot, restore, or task-router directory helpers.

## Interfaces and Dependencies

The source-of-truth interfaces for this tracker are:

- `crates/modal-rs/src/api.proto`
- `crates/modal-rs/src/task_command_router.proto`
- `crates/modal-rs/src/lib.rs`
- `crates/modal-rs/src/client.rs`
- `docs/product-specs/modal-rs-surface.md`
- The child plans in `docs/exec-plans/todo/`, `docs/exec-plans/active/`, and `docs/exec-plans/completed/`

After this pass, the current verified exclusions are:

- No `queue.rs` or `proxy.rs` module and no `ModalClient::{queues, queue, proxies, proxy}` namespace.
- No public volume commit/reload/rename APIs.
- No public sandbox connect-token, resource-usage, snapshot/restore, or task-router directory mount/snapshot APIs.
- No Rust-native Python-style app-authoring surface in this crate.

Change note (2026-03-07 / Codex): converted the umbrella tracker from an in-progress parity checklist into a completed truth-maintenance record, closed the remaining child plans with explicit deferment rationale, and aligned the surface snapshot with the current `lib.rs` exports.
