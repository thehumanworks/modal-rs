# Queues And Proxies Parity

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

This plan is resolved by documenting that queue and proxy parity has not landed in the current `modal-rs` surface. A maintainer should be able to inspect `crates/modal-rs/src/client.rs`, `crates/modal-rs/src/lib.rs`, and the completed tracker and see that queues and proxies remain deferred rather than silently unfinished.

## Progress

- [x] (2026-03-07 12:09Z) Captured queue and proxy gaps from `api.proto`, `modal-go`, and Python audit notes.
- [x] (2026-03-07 18:29Z) Audited the current crate surface and confirmed there is still no `queue.rs` or `proxy.rs`, no `ModalClient::{queues, queue, proxies, proxy}`, and no queue/proxy re-exports from `crates/modal-rs/src/lib.rs`.
- [x] (2026-03-07 18:29Z) Closed this plan without implementation and recorded the deferment rationale in this file and the umbrella tracker.

## Surprises & Discoveries

- Observation: `modal-go` already exposes ephemeral queues, blocking get/put operations, and queue deletion.
  Evidence: `modal-labs/modal-client` `go/queue.go`.
- Observation: Python exposes queue management plus list/create/delete helpers and partition behavior; the Rust crate exposes no queue API at all.
  Evidence: `modal-labs/modal-client` `py/modal/queue.py`; current Rust exports omit queue types.
- Observation: The protobuf service includes proxy create, list, delete, and IP attach/remove RPCs, but Python currently exposes lookup only.
  Evidence: `crates/modal-rs/src/api.proto` `Proxy*` RPCs and `modal-labs/modal-client` `py/modal/proxy.py`.
- Observation: The current `ModalClient` namespace roster is already broad after the completed parity work, but it still stops at apps/auth/domains/images/cloud bucket mounts/mounts/network file systems/secrets/dicts/functions/classes/environments/tunnels/volumes/workspaces.
  Evidence: `crates/modal-rs/src/client.rs` has no queue or proxy namespace methods.

## Decision Log

- Decision: Implement queue support as a first-class public surface in Rust.
  Rationale: Queue RPCs are clearly user-facing in proto, Go, and Python, and they map naturally to the crate’s existing object-service pattern.
  Date/Author: 2026-03-07 / Codex
- Decision: Add a short feasibility milestone for proxy create/delete/IP operations before committing to the full public surface.
  Rationale: Python intentionally restricts some proxy lifecycle behavior even though the proto exposes it; product policy may differ from raw transport capability.
  Date/Author: 2026-03-07 / Codex
- Decision: Close this plan without implementation for the current repository state.
  Rationale: This run is explicitly a tracker reconciliation pass, and the direct repo evidence still shows queue/proxy APIs are absent. Leaving the plan in `todo` would incorrectly suggest active execution rather than an acknowledged deferred gap.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: queues and proxies were absent from the public Rust surface.

Closed state: they are still absent, and this plan now documents that fact explicitly. No `Queue` or `Proxy` module, client namespace, tests, or surface-doc entries were added in this pass. Future queue/proxy work should reopen or supersede this plan when the repository is ready to ship that surface.

## Context and Orientation

The object-service pattern already exists in `crates/modal-rs/src/dict.rs`, `secret.rs`, `volume.rs`, and `sandbox.rs`. Queue and proxy parity would likely follow the same pattern in a future implementation. In the current repository state, though, the relevant verification points are negative checks: there is no `crates/modal-rs/src/queue.rs`, no `crates/modal-rs/src/proxy.rs`, no queue/proxy namespace on `ModalClient`, and no queue/proxy re-export in `crates/modal-rs/src/lib.rs`.

A “partition” in queue terms means a named sub-stream of items inside one logical queue. A “proxy” is a static outbound IP resource used by Modal workloads.

## Plan of Work

No code changes are taken under this closure. The work for this pass is to verify the gap directly from the repository, record that the surface remains unimplemented, and move the plan into `docs/exec-plans/completed/` so the umbrella tracker can truthfully close.

## Concrete Steps

Run from repository root `/Users/mish/.codex/worktrees/158a/modal-rs`.

    rg -n 'QueueClear|QueueDelete|QueueGetOrCreate|QueueGet|QueuePut|QueueList|ProxyGet|ProxyCreate|ProxyList|ProxyAddIp' crates/modal-rs/src/api.proto
    rg -n 'pub mod (queue|proxy)|pub use .*Queue|pub use .*Proxy' crates/modal-rs/src/lib.rs
    rg -n 'pub fn (queues|queue|proxies|proxy)' crates/modal-rs/src/client.rs

No cargo quality gates are required in this closure pass because no Rust source changed.

## Validation and Acceptance

Acceptance for this closure pass is met when:

- The repo inspection commands above show queue/proxy RPCs exist in `api.proto`.
- The same inspection shows no queue/proxy module, namespace, or public re-export in the shipped Rust crate.
- This plan and the umbrella tracker record that absence explicitly instead of leaving the work in `todo`.

## Idempotence and Recovery

The verification commands are read-only and safe to re-run. If future implementation starts, reopen or supersede this plan rather than deleting it so the deferment history remains visible.

## Artifacts and Notes

    2026-03-07 18:29Z verification snapshot:
    - `api.proto` still defines `Queue*` and `Proxy*` RPC families.
    - `lib.rs` exports no queue/proxy module or public types.
    - `client.rs` exports no queue/proxy namespace methods.

## Interfaces and Dependencies

Current verified state:

- `crates/modal-rs/src/api.proto` includes `Queue*` and `Proxy*` RPCs.
- `crates/modal-rs/src/lib.rs` has no queue/proxy public exports.
- `crates/modal-rs/src/client.rs` has no `ModalClient::{queues, queue, proxies, proxy}`.

Future implementation, if reopened, would likely add `queue.rs`, `proxy.rs`, new client namespaces, and public exports in `lib.rs`.

Change note (2026-03-07 / Codex): closed this plan without implementation after verifying that queue/proxy parity remains absent from the current shipped Rust surface.
