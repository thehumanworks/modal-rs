# Modal Rust SDK Parity Tracker

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this merge pass, the umbrella tracker is a truthful record of what `modal-rs` actually ships today. A maintainer should be able to inspect the completed child plans, [the surface snapshot](../../product-specs/modal-rs-surface.md), and `crates/modal-rs/src/lib.rs` and see one consistent story: shipped domains are marked complete, deliberate out-of-scope areas are documented, and no finished parity work is still described as missing.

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
- [x] (2026-03-07 19:20Z) Completed `docs/exec-plans/completed/queues-and-proxies.md` by merging the queue/proxy implementation branch onto the newer mainline and preserving the already-landed authoring/sandbox/volume surfaces.
- [x] (2026-03-07 19:20Z) Aligned `docs/product-specs/modal-rs-surface.md` with the fully merged public surface and moved this tracker into `docs/exec-plans/completed/`.

## Surprises & Discoveries

- Observation: Earlier tracker text became stale once the volume, sandbox, and authoring branches landed; the crate now exports those surfaces with real code, tests, and docs rather than leaving them as future work.
  Evidence: `crates/modal-rs/src/lib.rs`, `crates/modal-rs/src/volume.rs`, `crates/modal-rs/src/sandbox.rs`, and `crates/modal-rs/src/authoring.rs`.
- Observation: The queue/proxy branch had been cut before later mainline work, so merging it required preserving newer authoring, sandbox, and volume APIs while layering queue/proxy on top.
  Evidence: the branch diff against current `main` attempted to remove `authoring.rs`, advanced sandbox lifecycle exports, and volume lifecycle helpers that already existed in `crates/modal-rs/src/lib.rs`.
- Observation: The surface snapshot needed a follow-up pass to mention helper exports and module-level surfaces that were already public.
  Evidence: `docs/product-specs/modal-rs-surface.md` previously omitted `AgentImageBuilder`, `SandboxFilesystem`, `FileDescriptor`, and the public `config` module, all of which are available through `crates/modal-rs/src/lib.rs`.
- Observation: `QueueIterateOptions::default()` needed a real poll timeout rather than a derived zero duration.
  Evidence: `crates/modal-rs/src/queue.rs` originally derived `Default`, which would have left `item_poll_timeout` at `0s` and made default queue iteration behavior degenerate.

## Decision Log

- Decision: Track parity work by capability family rather than by individual RPC.
  Rationale: Most missing behavior needs shared Rust types, services, tests, and docs; per-RPC plans would fragment closely related work.
  Date/Author: 2026-03-07 / Codex
- Decision: Keep Python-style app authoring as a separate stream from the core proto/libmodal parity work.
  Rationale: The crate now ships a first authoring-metadata subset, but decorator/web/framework authoring still requires broader architectural decisions beyond straightforward control-plane wrapping.
  Date/Author: 2026-03-07 / Codex
- Decision: Merge the older queue/proxy branch by preserving current `main` for already-landed areas and layering the queue/proxy implementation forward manually.
  Rationale: A naïve merge would have regressed newer authoring, sandbox, and volume work simply because the queue/proxy branch predated those merges.
  Date/Author: 2026-03-07 / Codex
- Decision: Keep `docs/product-specs/modal-rs-surface.md` aligned with the actual exports in `crates/modal-rs/src/lib.rs` whenever merged parity work changes the public surface.
  Rationale: The tracker is only useful if the supporting surface snapshot remains accurate after each completed domain plan.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: the parity audit had already produced one umbrella tracker plus multiple domain plans, but several completed implementation streams were still represented as future work and the queue/proxy branch had not yet been integrated onto the newer mainline.

Completed state: app/environment lifecycle, auth/domain/workspace/tunnels, classes/function control, images/mounts/shared storage, sandbox snapshots/connectivity, volume lifecycle extras, Rust-native authoring metadata, and queue/proxy support are all now implemented with corresponding records under `docs/exec-plans/completed/`. The surface snapshot matches the merged `lib.rs` surface closely enough to serve as a maintained reference.

This tracker is therefore complete as a truth-maintenance artifact for the current repository state. It does not claim full proto or Python parity, but it no longer has any remaining parity child plan left open from this audit pass.

## Context and Orientation

The Rust SDK lives in `crates/modal-rs/`. The public export surface is defined in `crates/modal-rs/src/lib.rs`, while the user-facing service namespaces live on `ModalClient` in `crates/modal-rs/src/client.rs`. Control-plane and task-router protobuf source of truth live in `crates/modal-rs/src/api.proto` and `crates/modal-rs/src/task_command_router.proto`. Supporting docs live under `docs/product-specs/` and this `docs/exec-plans/` directory.

For this completed state, the key question is not "what could the proto support?" but "what does the repository actually export today?" The answer is determined directly from `lib.rs`, `client.rs`, the implementation files, and the completed plan set.

## Plan of Work

Complete each capability-family plan as implementation lands, and keep the surface snapshot in sync with the merged exports so future contributors can quickly tell which families are shipped and which areas remain intentionally out of scope.

## Concrete Steps

Run from repository root `/Users/mish/sandboxes/modal-rs`.

    find docs/exec-plans/active -maxdepth 1 -type f | sort
    find docs/exec-plans/completed -maxdepth 1 -type f | sort
    sed -n '1,260p' docs/product-specs/modal-rs-surface.md
    sed -n '1,260p' crates/modal-rs/src/lib.rs
    sed -n '180,320p' crates/modal-rs/src/client.rs
    rg -n 'pub mod (queue|proxy)|pub use .*Queue|pub use .*Proxy|queues\\(|proxies\\(' crates/modal-rs/src/lib.rs crates/modal-rs/src/client.rs

When a future parity family is expanded, follow the standard crate gates:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release

## Validation and Acceptance

This tracker is complete when every child plan is either implemented or intentionally closed with a documented rationale, and when `docs/product-specs/modal-rs-surface.md` matches the real exports in `crates/modal-rs/src/lib.rs`.

Human-verifiable acceptance for this state is:

- `docs/exec-plans/active/` contains no active plan from this tracker.
- `docs/exec-plans/completed/` contains this tracker plus all resolved child plans, including queues/proxies.
- Repo-state inspection shows `Queue`/`Proxy` modules and `ModalClient::{queues, queue, proxies, proxy}` in the shipped crate.
- `docs/product-specs/modal-rs-surface.md` reflects the merged authoring, sandbox, volume, and queue/proxy surfaces.

## Idempotence and Recovery

Re-reading or re-running the tracker steps is safe. If a future contributor expands proxy administration, authoring, or any other parity family, they should update this tracker and the surface snapshot in the same change so the completed audit record stays truthful.

## Artifacts and Notes

    2026-03-07 merged repository state:
    - `crates/modal-rs/src/authoring.rs` now provides typed schedule/retry/placement metadata.
    - `crates/modal-rs/src/volume.rs` now exposes commit/reload/rename helpers.
    - `crates/modal-rs/src/sandbox.rs` now exposes connect-token, tag, resource-usage,
      snapshot/restore, and directory snapshot helpers.
    - `crates/modal-rs/src/queue.rs` now exposes named/ephemeral queue lifecycle and data APIs.
    - `crates/modal-rs/src/proxy.rs` now exposes proxy lookup/list APIs.
    - `crates/modal-rs/src/client.rs` now includes `queues()` / `queue()` and
      `proxies()` / `proxy()` namespaces.

## Interfaces and Dependencies

The source-of-truth interfaces for this tracker are:

- `crates/modal-rs/src/api.proto`
- `crates/modal-rs/src/task_command_router.proto`
- `crates/modal-rs/src/lib.rs`
- `crates/modal-rs/src/client.rs`
- `docs/product-specs/modal-rs-surface.md`
- The child plans in `docs/exec-plans/completed/`

Change note (2026-03-07 / Codex): updated the umbrella tracker after merging the queue/proxy implementation branch onto the already-merged parity work so it now records the shipped authoring, sandbox, volume, and queue/proxy surfaces accurately and aligns the surface snapshot with the merged `lib.rs` exports.
