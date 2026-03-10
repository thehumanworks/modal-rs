# AGENTS.md

Context for AI coding agents working in the `crates/modal-rs` SDK crate.

## Start here

Treat this file as an index. The system of record for repository knowledge is under `docs/`.

- Architecture map: `../../docs/architecture/ARCHITECTURE.md`
- Design docs + beliefs: `../../docs/design-docs/`
- Product and parity specs: `../../docs/product-specs/`
- Cross-SDK references: `../../docs/references/`
- Execution plans and debt: `../../docs/exec-plans/`
- Quality scorecard: `../../docs/quality/QUALITY_SCORE.md`
- Integration validation runbook: `../../docs/quality/integration-validation.md`
- ADR history: `adrs/`

## Crate structure

```text
crates/modal-rs/
├── build.rs
├── Cargo.toml
├── README.md
├── adrs/
├── examples/
└── src/
    ├── lib.rs
    ├── client.rs
    ├── auth.rs
    ├── app.rs
    ├── cls.rs
    ├── cloud_bucket_mount.rs
    ├── domain.rs
    ├── function.rs
    ├── image.rs
    ├── mount.rs
    ├── network_file_system.rs
    ├── secret.rs
    ├── volume.rs
    ├── sandbox.rs
    ├── tunnel.rs
    ├── dict.rs
    ├── environment.rs
    ├── workspace.rs
    ├── output.rs
    ├── api.proto
    └── task_command_router.proto
```

## Guardrails

- Keep changes scoped to `modal-rs` unless explicitly asked otherwise.
- Update relevant docs in `../../docs/` when behavior or API surface changes.
- Keep examples and docs aligned with published crate behavior.

## Core implementation notes

- `ModalClient::connect()` configuration precedence:
  1. `MODAL_CONFIG_PATH` for config file location.
  2. `MODAL_PROFILE`, otherwise the first `active = true` profile.
  3. Env overrides: `MODAL_SERVER_URL`, `MODAL_TOKEN_ID`, `MODAL_TOKEN_SECRET`,
     `MODAL_ENVIRONMENT`, `MODAL_IMAGE_BUILDER_VERSION`, `MODAL_LOGLEVEL`,
     `MODAL_TASK_COMMAND_ROUTER_INSECURE`.
- Sandbox exec uses Task Command Router:
  - `SandboxGetTaskId` -> `TaskGetCommandRouterAccess` -> `TaskExecStart` /
    `TaskExecStdioRead` / `TaskExecWait`.
- Dict serialization parity:
  - Dict keys use Protocol 4 (`pickle::encode_string_proto4`).
  - Dict values use Protocol 2.
- Output streaming:
  - Use `output::enable_output` / `enable_output_with` when log output is required.
- Classes and function control:
  - `src/cls.rs` is the typed home for deployed class lookup/binding (`ClassGet` + `FunctionBindParams`).
  - `src/function.rs` owns user-facing function stats, scheduling updates, call-graph helpers, and high-level map helpers (`map`, `starmap`, `spawn_map`, `spawn_starmap`) while keeping raw `Map*` RPC types internal.
- Authoring metadata and lifecycle:
  - `src/authoring.rs` owns stable, data-only authoring metadata (`Schedule`, `Retries`, `SchedulerPlacement`) for future builder APIs.
  - `src/function_authoring.rs` owns typed function/class authoring builders for `FunctionPrecreate`, `FunctionCreate`, and `ClassCreate`.
  - `src/function.rs` owns the high-level prepared-artifact deployment flow (`deploy_prepared`) that composes function authoring plus app publish/deploy; keep automatic local Rust packaging explicitly out of scope.
  - Keep deprecated scheduler-placement proto fields out of the stable Rust surface even if upstream Python still exposes them experimentally.
  - Retry delays serialize through millisecond protobuf fields, so validation must reject sub-millisecond `Duration` values instead of truncating them silently.
- Queues and proxies:
  - `src/queue.rs` owns typed queue lifecycle/data APIs, including heartbeat-managed ephemeral queues, queue-local pickle serialization, and partition validation.
  - `src/proxy.rs` owns typed proxy lookup/listing; proxy provisioning and IP administration RPCs intentionally remain unwrapped for now to match public SDK product scope.
- Explicit tunnel lifecycle:
  - `TunnelStart` / `TunnelStop` are wrapped in `src/tunnel.rs`, not `src/sandbox.rs`, because the proto RPCs are global and do not take a sandbox identifier.
- Advanced sandbox lifecycle:
  - `src/sandbox.rs` owns typed connect-token creation, tag/resource-usage helpers, checkpoint snapshot get/poll/wait/restore flows, and task-router-backed directory mount/snapshot helpers.
  - Checkpoint snapshot/restore only works for sandboxes created with `SandboxOptions::with_enable_snapshot(true)`; filesystem image snapshots stay available without that opt-in.
  - `SandboxRestoreRequest` name handling is tri-state; preserve the difference between unspecified, explicit no-name, and explicit string overrides.
- Image and shared storage:
  - `src/image.rs` includes explicit private-registry constructors for static credentials, AWS ECR, and GCP Artifact Registry.
  - `src/cloud_bucket_mount.rs` is a typed config wrapper, not a service namespace.
  - `src/mount.rs` and `src/network_file_system.rs` own the public mount/shared-storage surfaces.
  - `src/blob_transfer.rs` centralizes blob upload/download helpers used by large mount/shared-storage payloads.

## Testing

```bash
cargo test -p modal-rs
```

Prefer deterministic offline tests; gate live integration tests with `#[ignore]`.
