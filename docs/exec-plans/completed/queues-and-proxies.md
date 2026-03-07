# Queues And Proxies Parity

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this work lands, Rust users will be able to use Modal queues and proxies through first-class SDK types instead of raw protobuf escape hatches. They should be able to create or look up queues, enqueue and dequeue values, inspect queue length or iterate items, and look up or administer proxies where the control plane allows it.

## Progress

- [x] (2026-03-07 12:09Z) Captured queue and proxy gaps from `api.proto`, `modal-go`, and Python audit notes.
- [x] (2026-03-07 12:53Z) Added `crates/modal-rs/src/queue.rs` with typed queue lifecycle/data APIs, partition validation, blocking get/put helpers, queue iteration, and heartbeat-managed ephemeral queues.
- [x] (2026-03-07 12:57Z) Added `crates/modal-rs/src/proxy.rs` with typed proxy lookup/list surfaces and explicit omission of provisioning/IP-admin RPCs.
- [x] (2026-03-07 12:58Z) Wired `ModalClient::{queues,queue,proxies,proxy}` in `crates/modal-rs/src/client.rs` and exported the new queue/proxy types from `crates/modal-rs/src/lib.rs`.
- [x] (2026-03-07 19:20Z) Added offline tests covering queue partition/request helpers, queue serialization assumptions, and proxy response mapping; corrected `QueueIterateOptions::default()` so default iteration uses a real poll timeout instead of zero-duration polling.
- [x] (2026-03-07 19:20Z) Updated the surface spec, architecture map, tracker docs, and both applicable `AGENTS.md` files to document queue behavior and the deliberate proxy scope.
- [x] (2026-03-07 19:20Z) Ran `cargo fmt --all`, `cargo clippy -p modal-rs -- -D warnings`, `cargo test -p modal-rs`, and `cargo build -p modal-rs --release` successfully on top of the already-merged authoring/sandbox/volume work.

## Surprises & Discoveries

- Observation: `modal-go` already exposes ephemeral queues, blocking get/put operations, and queue deletion.
  Evidence: `modal-labs/modal-client` `go/queue.go`.
- Observation: Python exposes queue management plus list/create/delete helpers and partition behavior; the Rust crate exposes no queue API at all.
  Evidence: `modal-labs/modal-client` `py/modal/queue.py`; current Rust exports omit queue types.
- Observation: The protobuf service includes proxy create, list, delete, and IP attach/remove RPCs, but Python currently exposes lookup only.
  Evidence: `crates/modal-rs/src/api.proto` `Proxy*` RPCs and `modal-labs/modal-client` `py/modal/proxy.py`.
- Observation: `ProxyList` has no environment selector in the current proto, so any environment scoping has to happen via per-item metadata or a future server-side RPC change.
  Evidence: `crates/modal-rs/src/api.proto` `ProxyList(google.protobuf.Empty)` plus `Proxy.environment_name` in the response payload.
- Observation: Queue partition semantics are stricter than plain object naming: the default partition is encoded as empty bytes, while named partitions must be 1-64 bytes and default to a 24-hour TTL after the last put.
  Evidence: current `modal-go` `go/queue.go`, current Python `py/modal/queue.py`, and the `QueuePutRequest` / `Queue*partition*` fields in `crates/modal-rs/src/api.proto`.
- Observation: The queue/proxy branch had been cut before later authoring/sandbox/volume merges, so integrating it required preserving newer mainline surface changes instead of taking its older docs wholesale.
  Evidence: the branch’s `lib.rs`, architecture, and plan docs predated `authoring.rs`, sandbox snapshot/connectivity helpers, and volume lifecycle helpers that are already present on current `main`.

## Decision Log

- Decision: Implement queue support as a first-class public surface in Rust.
  Rationale: Queue RPCs are clearly user-facing in proto, Go, and Python, and they map naturally to the crate’s existing object-service pattern.
  Date/Author: 2026-03-07 / Codex
- Decision: Add a short feasibility milestone for proxy create/delete/IP operations before committing to the full public surface.
  Rationale: Python intentionally restricts some proxy lifecycle behavior even though the proto exposes it; product policy may differ from raw transport capability.
  Date/Author: 2026-03-07 / Codex
- Decision: Keep Rust proxy support scoped to lookup and list for this plan.
  Rationale: Current upstream Go and Python SDKs stop at lookup despite the proto exposing provisioning/admin RPCs, so exposing them in Rust now would be a product-policy guess rather than parity-driven evidence.
  Date/Author: 2026-03-07 / Codex
- Decision: Model queue blocking behavior in Rust with typed option structs returning `Option<T>` / `Vec<T>` instead of introducing a queue-specific error enum.
  Rationale: The crate already favors `Result<Option<_>>` over bespoke empty/not-found exception types, and this keeps queue ergonomics aligned with Rust conventions while preserving blocking/non-blocking behavior.
  Date/Author: 2026-03-07 / Codex
- Decision: Give `QueueIterateOptions` a non-zero default poll timeout.
  Rationale: A derived zero-duration default would make `Queue::iterate()` effectively broken unless every caller overrode the timeout manually.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: queues and proxies are absent from the public Rust surface. Final state: typed queue lifecycle/data APIs and proxy lookup/list APIs now exist in the working tree, the intentional proxy omissions are documented, and all required quality gates (`fmt`, `clippy`, `test`, `build --release`) are green.

## Context and Orientation

The object-service pattern already exists in `crates/modal-rs/src/dict.rs`, `secret.rs`, `volume.rs`, and `sandbox.rs`. Those files are the templates for naming, option structs, and test style. Queue payloads are serialized bytes on the wire; `modal-go` uses pickle-compatible serialization for queue values, so the Rust implementation should reuse `crates/modal-rs/src/pickle.rs` unless direct evidence proves otherwise. Protobuf request and response types live in `crates/modal-rs/src/api.proto` under `Queue*` and `Proxy*`.

A “partition” in queue terms means a named sub-stream of items inside one logical queue. A “proxy” is a static outbound IP resource used by Modal workloads.

## Plan of Work

Create `crates/modal-rs/src/queue.rs` with a namespaced `QueueService`, a `Queue` object, and option structs for create, delete, get, put, list, clear, and partition selection. Follow the existing object model used by `Dict` and `Volume`: object struct plus service namespace plus list/info structs. Include ephemeral queue support with heartbeat management if the proto and parity references support it.

Create `crates/modal-rs/src/proxy.rs` with at minimum `Proxy`, `ProxyService`, and lookup/list methods. Before exposing create/delete/IP administration publicly, add a small test-backed decision point documenting whether the SDK should surface them directly or preserve product-level restrictions. After the modules land, update `client.rs`, `lib.rs`, and the surface spec.

## Concrete Steps

Run from repository root `/Users/mish/sandboxes/modal-rs`.

    rg -n 'QueueClear|QueueDelete|QueueGetOrCreate|QueueGet|QueuePut|QueueList|ProxyGet|ProxyCreate|ProxyList|ProxyAddIp' crates/modal-rs/src/api.proto
    sed -n '1,260p' crates/modal-rs/src/dict.rs
    sed -n '1,260p' crates/modal-rs/src/secret.rs

After implementation:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release

If a proxy product-policy decision is needed, record it in `Decision Log` and note the unsupported methods in `docs/product-specs/modal-rs-surface.md`.

## Validation and Acceptance

Acceptance is met when a Rust user can:

- Create or look up a named queue.
- Create an ephemeral queue if the server supports it.
- Put values, get values, clear partitions, inspect length, and list queues.
- Look up proxies by name and list them, with any additional create/delete/IP methods either implemented or explicitly documented as intentionally omitted.

Tests must cover queue serialization compatibility, request construction, and proxy response mapping.

## Idempotence and Recovery

The new modules are additive and safe to recreate if partially implemented. If queue serialization proves incompatible with existing `pickle.rs`, add a narrow helper in `queue.rs` rather than changing dict/function serialization semantics globally. If proxy administration is rejected for product reasons, keep lookup/list support and document the omission instead of deleting the module.

## Artifacts and Notes

    2026-03-07 integrated-state verification:
    - `cargo fmt --all` -> success
    - `cargo clippy -p modal-rs -- -D warnings` -> success
    - `cargo test -p modal-rs` -> success on the merged mainline state (`185` unit tests and `6` doc tests)
    - `cargo build -p modal-rs --release` -> success

## Interfaces and Dependencies

Expected files and surfaces:

- `crates/modal-rs/src/queue.rs`
- `crates/modal-rs/src/proxy.rs`
- `crates/modal-rs/src/client.rs`
- `crates/modal-rs/src/lib.rs`
- `crates/modal-rs/src/pickle.rs`
- `docs/product-specs/modal-rs-surface.md`

At completion, `ModalClient` should expose `queues()` and `proxies()` namespaces, and `lib.rs` should publicly export the new types.

Change note (2026-03-07 / Codex): updated the completed plan after merging the older queue/proxy branch onto the newer mainline, preserved the newer authoring/sandbox/volume surfaces during conflict resolution, and fixed the zero-timeout default in `QueueIterateOptions`.
