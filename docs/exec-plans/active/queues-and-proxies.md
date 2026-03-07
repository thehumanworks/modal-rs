# Queues And Proxies Parity

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this work lands, Rust users will be able to use Modal queues and proxies through first-class SDK types instead of raw protobuf escape hatches. They should be able to create or look up queues, enqueue and dequeue values, inspect queue length or iterate items, and look up or administer proxies where the control plane allows it.

## Progress

- [x] (2026-03-07 12:09Z) Captured queue and proxy gaps from `api.proto`, `modal-go`, and Python audit notes.
- [ ] Add a new `queue.rs` module with `Queue`, `QueueService`, and typed option/result structs.
- [ ] Add a new `proxy.rs` module with `Proxy`, `ProxyService`, and typed option/result structs.
- [ ] Wire new namespaces into `crates/modal-rs/src/client.rs` and exports into `crates/modal-rs/src/lib.rs`.
- [ ] Add offline tests for queue serialization and request mapping.
- [ ] Document any deliberate divergence between protobuf support and product policy for proxies.

## Surprises & Discoveries

- Observation: `modal-go` already exposes ephemeral queues, blocking get/put operations, and queue deletion.
  Evidence: `modal-labs/modal-client` `go/queue.go`.
- Observation: Python exposes queue management plus list/create/delete helpers and partition behavior; the Rust crate exposes no queue API at all.
  Evidence: `modal-labs/modal-client` `py/modal/queue.py`; current Rust exports omit queue types.
- Observation: The protobuf service includes proxy create, list, delete, and IP attach/remove RPCs, but Python currently exposes lookup only.
  Evidence: `crates/modal-rs/src/api.proto` `Proxy*` RPCs and `modal-labs/modal-client` `py/modal/proxy.py`.

## Decision Log

- Decision: Implement queue support as a first-class public surface in Rust.
  Rationale: Queue RPCs are clearly user-facing in proto, Go, and Python, and they map naturally to the crate’s existing object-service pattern.
  Date/Author: 2026-03-07 / Codex
- Decision: Add a short feasibility milestone for proxy create/delete/IP operations before committing to the full public surface.
  Rationale: Python intentionally restricts some proxy lifecycle behavior even though the proto exposes it; product policy may differ from raw transport capability.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: queues and proxies are absent from the public Rust surface. Completion means a Rust user can manage queues and at least reference proxies from named objects, with explicit docs if any proxy administration RPC is intentionally not surfaced.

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

    Missing Rust capability in scope:
    - Queue: create/from-name, ephemeral, delete, clear, get/get-many, put/put-many, len, list
    - Proxy: from-name, list, and possibly create/delete/IP administration depending on product policy

## Interfaces and Dependencies

Expected files and surfaces:

- `crates/modal-rs/src/queue.rs`
- `crates/modal-rs/src/proxy.rs`
- `crates/modal-rs/src/client.rs`
- `crates/modal-rs/src/lib.rs`
- `crates/modal-rs/src/pickle.rs`
- `docs/product-specs/modal-rs-surface.md`

At completion, `ModalClient` should expose `queues()` and `proxies()` namespaces, and `lib.rs` should publicly export the new types.
