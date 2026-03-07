# Modal Rust SDK Parity Tracker

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this merge pass, the umbrella tracker is a truthful record of what `modal-rs` actually ships today and what remains intentionally deferred. A maintainer should be able to inspect the completed child plans, [the surface snapshot](../../product-specs/modal-rs-surface.md), and `crates/modal-rs/src/lib.rs` and see one consistent story: shipped domains are marked complete, the remaining deferred domain is explicitly documented, and no unfinished parity work is being silently implied by this tracker.

## Progress

- [x] (2026-03-07 12:09Z) Created the umbrella parity tracker and split the work into domain-specific ExecPlans.
- [x] (2026-03-07 12:09Z) Reviewed the plan set for fresh-context pickup and marked it as `todo` rather than `active`.
- [x] (2026-03-07 13:22Z) Completed `docs/exec-plans/completed/app-lifecycle-and-environments.md`.
- [x] (2026-03-07 14:06Z) Completed `docs/exec-plans/completed/auth-domains-workspace-and-tunnels.md`.
- [x] (2026-03-07 16:23Z) Completed `docs/exec-plans/completed/classes-and-function-control-plane.md`.
- [x] (2026-03-07 17:44Z) Completed `docs/exec-plans/completed/images-mounts-and-shared-storage.md`.
- [x] (2026-03-07 17:57Z) Completed `docs/exec-plans/completed/sandbox-snapshots-and-connectivity.md`.
- [x] (2026-03-07 18:38Z) Completed `docs/exec-plans/completed/python-app-authoring-surface.md`.
- [x] (2026-03-07 18:35Z) Completed `docs/exec-plans/completed/volume-lifecycle-extras.md`.
- [x] (2026-03-07 18:29Z) Audited the remaining queue/proxy gap against the exported namespaces in `crates/modal-rs/src/client.rs`, the public re-exports in `crates/modal-rs/src/lib.rs`, and the implementation files under `crates/modal-rs/src/`.
- [x] (2026-03-07 18:29Z) Closed `docs/exec-plans/completed/queues-and-proxies.md` without implementation after confirming that queue/proxy APIs are still absent from the current shipped crate surface.
- [x] (2026-03-07 19:00Z) Aligned `docs/product-specs/modal-rs-surface.md` with the merged public surface and moved this tracker into `docs/exec-plans/completed/`.

## Surprises & Discoveries

- Observation: Earlier tracker text became stale once the volume, sandbox, and authoring branches landed; the crate now exports those surfaces with real code, tests, and docs rather than leaving them as future work.
  Evidence: `crates/modal-rs/src/lib.rs`, `crates/modal-rs/src/volume.rs`, `crates/modal-rs/src/sandbox.rs`, and `crates/modal-rs/src/authoring.rs`.
- Observation: After the merged branches landed, the remaining proto-facing parity gap narrowed to queues and proxies.
  Evidence: `crates/modal-rs/src/lib.rs` still lacks queue/proxy exports and `crates/modal-rs/src/client.rs` still lacks `queues()` / `proxies()` namespaces.
- Observation: The surface snapshot needed a follow-up pass to mention helper exports and module-level surfaces that were already public.
  Evidence: `docs/product-specs/modal-rs-surface.md` previously omitted `AgentImageBuilder`, `SandboxFilesystem`, `FileDescriptor`, and the public `config` module, all of which are available through `crates/modal-rs/src/lib.rs`.

## Decision Log

- Decision: Track parity work by capability family rather than by individual RPC.
  Rationale: Most missing behavior needs shared Rust types, services, tests, and docs; per-RPC plans would fragment closely related work.
  Date/Author: 2026-03-07 / Codex
- Decision: Keep Python-style app authoring as a separate stream from the core proto/libmodal parity work.
  Rationale: The crate now ships a first authoring-metadata subset, but decorator/web/framework authoring still requires broader architectural decisions beyond straightforward control-plane wrapping.
  Date/Author: 2026-03-07 / Codex
- Decision: Resolve the queue/proxy plan by documenting its deferment instead of leaving it in `todo`.
  Rationale: The direct repo evidence still shows queue/proxy APIs are absent from the shipped crate, so the honest outcome is to record that deferred gap explicitly rather than imply active implementation.
  Date/Author: 2026-03-07 / Codex
- Decision: Keep `docs/product-specs/modal-rs-surface.md` aligned with the actual exports in `crates/modal-rs/src/lib.rs` whenever merged parity work changes the public surface.
  Rationale: The tracker is only useful if the supporting surface snapshot remains accurate after each completed domain plan.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: the parity audit had already produced one umbrella tracker plus multiple domain plans, but several completed implementation streams were still represented as future work, and the remaining queue/proxy gap was still sitting in `todo`.

Completed state: app/environment lifecycle, auth/domain/workspace/tunnels, classes/function control, images/mounts/shared storage, sandbox snapshots/connectivity, volume lifecycle extras, and the first Python app-authoring metadata subset are all implemented with corresponding plan records under `docs/exec-plans/completed/`. The remaining deferred domain is queues/proxies, which is now documented explicitly as not yet shipped. The surface snapshot now matches the merged `lib.rs` surface closely enough to serve as a maintained reference.

This tracker is therefore complete as a truth-maintenance artifact for the current repository state. It does not claim full proto or Python parity; it records exactly which parity streams shipped and which stream remains deferred.

## Context and Orientation

The Rust SDK lives in `crates/modal-rs/`. The public export surface is defined in `crates/modal-rs/src/lib.rs`, while the user-facing service namespaces live on `ModalClient` in `crates/modal-rs/src/client.rs`. Control-plane and task-router protobuf source of truth live in `crates/modal-rs/src/api.proto` and `crates/modal-rs/src/task_command_router.proto`. Supporting docs live under `docs/product-specs/` and this `docs/exec-plans/` directory.

For this completed state, the key question is not "what could the proto support?" but "what does the repository actually export today?" The answer is determined directly from `lib.rs`, `client.rs`, the implementation files, and the completed plan set.

## Plan of Work

Complete each capability-family plan as implementation lands, and move any still-deferred family into an explicit completed-with-rationale state rather than leaving it implied in `todo`. Keep the surface snapshot in sync with the merged exports so future contributors can quickly tell which families are shipped, which are intentionally out of scope, and which are still absent.

## Concrete Steps

Run from repository root `/Users/mish/sandboxes/modal-rs`.

    find docs/exec-plans/active -maxdepth 1 -type f | sort
    find docs/exec-plans/completed -maxdepth 1 -type f | sort
    sed -n '1,260p' docs/product-specs/modal-rs-surface.md
    sed -n '1,260p' crates/modal-rs/src/lib.rs
    sed -n '180,320p' crates/modal-rs/src/client.rs
    rg -n 'pub mod (queue|proxy)|pub use .*Queue|pub use .*Proxy|queues\\(|proxies\\(' crates/modal-rs/src/lib.rs crates/modal-rs/src/client.rs

When a future deferred family is implemented, follow the standard crate gates:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release

## Validation and Acceptance

This tracker is complete when every child plan is either implemented or intentionally closed with a documented rationale, and when `docs/product-specs/modal-rs-surface.md` matches the real exports in `crates/modal-rs/src/lib.rs`.

Human-verifiable acceptance for this state is:

- `docs/exec-plans/active/` contains no active plan from this tracker.
- `docs/exec-plans/completed/` contains this tracker plus all resolved child plans.
- Repo-state inspection shows no queue/proxy namespaces in the current shipped crate.
- `docs/product-specs/modal-rs-surface.md` reflects the merged authoring, sandbox, and volume lifecycle surfaces.

## Idempotence and Recovery

Re-reading or re-running the tracker steps is safe. If a future contributor implements queues/proxies, they should either reopen the deferred plan or create a superseding plan, then update this tracker and the surface snapshot in the same change. Do not silently delete the deferment rationale; preserve the history of why the plan stopped here.

## Artifacts and Notes

    2026-03-07 merged repository state:
    - `crates/modal-rs/src/authoring.rs` now provides typed schedule/retry/placement metadata.
    - `crates/modal-rs/src/volume.rs` now exposes commit/reload/rename helpers.
    - `crates/modal-rs/src/sandbox.rs` now exposes connect-token, tag, resource-usage,
      snapshot/restore, and directory snapshot helpers.
    - `crates/modal-rs/src/client.rs` still has no queue/proxy namespace.

## Interfaces and Dependencies

The source-of-truth interfaces for this tracker are:

- `crates/modal-rs/src/api.proto`
- `crates/modal-rs/src/task_command_router.proto`
- `crates/modal-rs/src/lib.rs`
- `crates/modal-rs/src/client.rs`
- `docs/product-specs/modal-rs-surface.md`
- The child plans in `docs/exec-plans/completed/`

After this pass, the current verified deferred area is:

- No `queue.rs` or `proxy.rs` module and no `ModalClient::{queues, queue, proxies, proxy}` namespace.

Change note (2026-03-07 / Codex): updated the umbrella tracker after merging the open parity branches so it now records the shipped authoring, sandbox, and volume surfaces accurately, closes the queue/proxy gap explicitly as deferred, and aligns the surface snapshot with the merged `lib.rs` exports.
