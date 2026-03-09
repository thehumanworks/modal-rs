# modal-rs SDK Container And Cluster Surface

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this plan lands, `modal-rs` should expose typed container/task and cluster inspection/exec primitives that already exist in protobuf but are currently only reachable via raw proto usage in other SDKs. This unblocks `modalrs` CLI parity for `container` and optional hidden `cluster` command families without embedding raw protobuf in CLI code.

Users should be able to list active containers, execute commands in a target task/container, stream output, and stop containers through typed Rust APIs.

## Progress

- [x] (2026-03-09 13:05Z) Verified protobuf RPC support for `TaskList`, `ContainerExec`, `ContainerExecGetOutput`, `ContainerExecWait`, `ContainerStop`, `ClusterList`, and `ClusterGet`.
- [x] (2026-03-09 13:05Z) Verified current `modal-rs` public surface has no container/cluster module exports.
- [x] (2026-03-09 13:05Z) Verified Python CLI behavior and UX reference in `py/modal/cli/container.py` and `py/modal/cli/cluster.py`.
- [x] (2026-03-09 14:14Z) Added typed SDK module for container/task lifecycle wrappers in `crates/modal-rs/src/container.rs`.
- [x] (2026-03-09 14:14Z) Added typed SDK module for cluster list/get wrappers in `crates/modal-rs/src/cluster.rs`.
- [x] (2026-03-09 14:14Z) Exported `containers()`/`clusters()` service namespaces from `ModalClient` and re-exported related types from `lib.rs`.
- [x] (2026-03-09 14:14Z) Added unit tests for request/response mapping and ID validation in new container/cluster modules.
- [ ] Add ignored live integration tests for container list/exec/stop and cluster list/get (read-only when no cluster fixtures are available).
- [x] (2026-03-09 14:14Z) Updated architecture/surface docs and AGENTS durable notes for new container/cluster APIs.

## Surprises & Discoveries

- Observation: Proto has container and cluster read/exec/stop APIs, but there is no first-class Rust wrapper module.
  Evidence: `crates/modal-rs/src/api.proto` RPC definitions versus `crates/modal-rs/src/lib.rs`.
- Observation: Python `container` CLI treats both `sb-` and `ta-` IDs as valid entry points by resolving sandbox to task where needed.
  Evidence: `modal-labs/modal-client` `py/modal/cli/container.py`.
- Observation: Cluster CLI exists in Python but is hidden behind beta status.
  Evidence: `py/modal/cli/entry_point.py` adds `cluster_cli` with `hidden=True`.
- Observation: Current protocol has `ClusterList` and `ClusterGet`, but no cluster-create or cluster-stop RPC in this contract.
  Evidence: `crates/modal-rs/src/api.proto` service definitions.
- Observation: Container exec streaming likely needs typed wrappers over multiple RPCs (`ContainerExec`, `ContainerExecPutInput`, `ContainerExecGetOutput`, `ContainerExecWait`), not just a one-shot call.
  Evidence: protobuf RPC set and Python `_ContainerProcess` flow.

## Decision Log

- Decision: Implement typed container and cluster wrappers in SDK before CLI command work.
  Rationale: Keeps CLI logic clean and aligned with existing repository architecture.
  Date/Author: 2026-03-09 / Codex
- Decision: Keep cluster scope read-only (`list`/`get`) in this pass.
  Rationale: Current protocol does not expose cluster provisioning/termination RPCs.
  Date/Author: 2026-03-09 / Codex
- Decision: Model container exec as a typed session/handle with explicit `wait` and output polling.
  Rationale: Matches protocol semantics and avoids brittle ad hoc loops in CLI code.
  Date/Author: 2026-03-09 / Codex
- Decision: Preserve ID-prefix compatibility (`sb-`, `ta-`) at the SDK boundary where practical.
  Rationale: Aligns with user-facing Python behavior and simplifies CLI parity.
  Date/Author: 2026-03-09 / Codex

## Outcomes & Retrospective

Initial state: container and cluster capabilities are protocol-available but absent from typed Rust exports.

Target state: typed `ContainerService` and `ClusterService` surfaces exist, are exported, have unit coverage, and include integration evidence for real container exec/stop behavior. Remaining cluster lifecycle gaps are explicitly documented as protocol limits.

## Context and Orientation

Relevant Rust files:

    crates/modal-rs/src/api.proto
    crates/modal-rs/src/client.rs
    crates/modal-rs/src/lib.rs
    crates/modal-rs/src/sandbox.rs

Likely new Rust modules:

    crates/modal-rs/src/container.rs
    crates/modal-rs/src/cluster.rs

Python parity references:

    modal-labs/modal-client
    - py/modal/cli/container.py
    - py/modal/cli/cluster.py
    - py/modal/container_process.py

Definitions used in this plan:

- “Container” means a running task ID (`ta-...`) or sandbox-resolved task.
- “Cluster” means multi-node task grouping exposed by `ClusterList`/`ClusterGet`.

## Plan of Work

Start by adding `container.rs` with typed data structures (`ContainerInfo`, `ContainerExecRequestOptions`, `ContainerExecSession`, `ContainerExecOutputChunk`, `ContainerExecExitStatus`) and a service wrapper that owns request construction. Include helpers to normalize IDs when callers provide sandbox IDs.

Then add `cluster.rs` with typed read-only wrappers (`ClusterInfo`, `ClusterNodeInfo`) and service methods for list/get.

Wire both namespaces into `ModalClient` (`containers()` and `clusters()`) and re-export from `lib.rs`. Keep all generated protobuf types internal.

Add unit tests for ID validation, request mapping, response mapping, and error conversion. Add ignored live integration tests for container list/exec/stop using disposable sandbox fixtures; add cluster list/get integration only when fixtures exist, otherwise mark the exact fixture gap.

Update docs (`modal-rs-surface.md`) and AGENTS notes once behavior is confirmed.

## Concrete Steps

Run all commands from `/Users/mish/sandboxes/modal-rs`.

Protocol and baseline inspection:

    rg -n "TaskList|ContainerExec|ContainerExecGetOutput|ContainerExecPutInput|ContainerExecWait|ContainerStop|ClusterList|ClusterGet" crates/modal-rs/src/api.proto
    rg -n "pub mod|pub use .*Service" crates/modal-rs/src/lib.rs
    rg -n "pub fn .*\\(&mut self\\) -> .*Service" crates/modal-rs/src/client.rs
    wit sed -n '1,260p' modal-labs/modal-client py/modal/cli/container.py
    wit sed -n '1,260p' modal-labs/modal-client py/modal/cli/cluster.py

Implementation and verification:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release

Suggested live integration command names:

    cargo test -p modal-rs container_exec_live_roundtrip -- --ignored --exact
    cargo test -p modal-rs container_stop_live_roundtrip -- --ignored --exact
    cargo test -p modal-rs cluster_list_get_live_roundtrip -- --ignored --exact

## Validation and Acceptance

Acceptance is met when:

- `modal-rs` exports typed container and cluster services from `lib.rs`,
- container list/exec/wait/stop are callable without raw protobuf types,
- cluster list/get are callable through typed methods,
- unit tests verify core mapping and validation behavior,
- live integration proves container exec and stop flows on real Modal resources with cleanup.

Final report must include validation mode, commands, observed behavior, created resources, and cleanup status.

## Idempotence and Recovery

Keep changes additive: do not change existing sandbox exec APIs while adding container wrappers.

Live tests must create deterministic throwaway resources and terminate them on both success and failure paths. If cleanup fails, log IDs and attempted cleanup commands before retrying.

If cluster fixtures are unavailable, keep cluster integration tests ignored with explicit fixture notes rather than deleting cluster wrappers.

## Artifacts and Notes

Protocol evidence at plan creation:

    Available:
    - TaskList
    - ContainerExec / ContainerExecGetOutput / ContainerExecPutInput / ContainerExecWait
    - ContainerStop
    - ClusterList / ClusterGet

    Not available in this contract:
    - ClusterCreate
    - ClusterStop/Delete

Current Rust gap:

    `crates/modal-rs/src/lib.rs` exports no `container` or `cluster` module/service today.

Python reference behavior:

    `py/modal/cli/container.py` implements list/logs/exec/stop and handles both `sb-` and `ta-` IDs.

## Interfaces and Dependencies

Expected files:

- `crates/modal-rs/src/container.rs` (new)
- `crates/modal-rs/src/cluster.rs` (new)
- `crates/modal-rs/src/client.rs` (service accessors)
- `crates/modal-rs/src/lib.rs` (module + re-export)
- `docs/product-specs/modal-rs-surface.md`
- `AGENTS.md` (`## modal-rs notes`) if durable behavior contracts are added

Dependencies:

- No strict dependency on other new plans.
- This plan is a prerequisite for full CLI `container` and optional `cluster` command parity work.

Explicit scope boundary:

- No cluster lifecycle creation/termination APIs in this pass due protocol limits.

Change note (2026-03-09 / Codex): Created this ExecPlan to add typed SDK coverage for already-available container/task and cluster RPC surfaces, with explicit read-only cluster scope due protocol constraints.
Change note (2026-03-09 / Codex): Updated after implementation of `container.rs`/`cluster.rs` wrappers, client/lib exports, and unit coverage; live ignored SDK integration tests remain pending.
