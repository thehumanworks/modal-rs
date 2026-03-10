# modal-rs Architecture Map

## Purpose

`modal-rs` provides ergonomic Rust abstractions over Modal's gRPC APIs while preserving an escape
hatch to underlying protocol messages where needed.

This architecture map is scoped to the published SDK crate and intentionally excludes `crates/agi`.

## Workspace map

```text
modal-rs/
├── .github/workflows/
│   └── publish-modal-rs.yml   # crates.io publish automation on version bumps to main
├── crates/modal-rs/
│   ├── src/
│   │   ├── client.rs              # connection, auth/config, service namespaces
│   │   ├── auth.rs                # auth token + token-flow helpers
│   │   ├── app.rs                 # app lifecycle + logs
│   │   ├── authoring.rs           # typed proto-backed authoring metadata
│   │   ├── cluster.rs             # cluster list/get inspection APIs
│   │   ├── cls.rs                 # deployed class lookup + binding
│   │   ├── cloud_bucket_mount.rs  # typed external bucket mount config
│   │   ├── container.rs           # container/task list/exec/stop APIs
│   │   ├── domain.rs              # custom-domain management
│   │   ├── function.rs            # function lookup/invoke/spawn + prepared-artifact deployment
│   │   ├── image.rs               # image builder abstractions
│   │   ├── mount.rs               # explicit mount objects + upload flows
│   │   ├── network_file_system.rs # shared-volume APIs under product-facing naming
│   │   ├── sandbox.rs             # sandbox lifecycle + exec + tunnels + snapshots/connectivity
│   │   ├── proxy.rs               # proxy lookup/list APIs
│   │   ├── queue.rs               # queue lifecycle + data operations
│   │   ├── tunnel.rs              # explicit tunnel start/stop APIs
│   │   ├── volume.rs              # volume lifecycle, upload/download, and listing helpers
│   │   ├── dict.rs                # dict APIs + serialization interop
│   │   ├── secret.rs              # secret lifecycle
│   │   ├── environment.rs         # environment APIs
│   │   ├── workspace.rs           # workspace lookup + billing reports
│   │   ├── output.rs              # optional output streaming gate
│   │   ├── api.proto              # control-plane proto source
│   │   └── task_command_router.proto
│   └── adrs/
└── docs/
```

## Layering model

1. **Protocol layer**: `api.proto`, `task_command_router.proto`, generated tonic/prost types.
2. **Transport/client layer**: gRPC channel setup, config resolution, request metadata.
3. **Service layer**: type-specific APIs (apps, functions, sandboxes, volumes, etc.).
4. **Ergonomic layer**: high-level structs/options and typed helper utilities.
5. **Examples/docs layer**: usage patterns and operational guidance.

## Invariants

- Prefer typed option structs with `Default` for additive API evolution.
- Keep data-only authoring metadata (`Schedule`, `Retries`, `SchedulerPlacement`) separate from RPC service namespaces until the crate has a Rust-native function-definition story.
- Keep prepared remote-function deployment in `src/function.rs` as a composition layer over `src/function_authoring.rs` and `src/app.rs`; do not blur that boundary into automatic local Rust packaging.
- Keep protobuf definitions in `src/*.proto`; do not hand-edit generated output.
- Keep serialization parity for Dict/function payloads explicit (CBOR/Pickle handling).
- Keep sandbox lifecycle APIs typed in `src/sandbox.rs`; wrap control-plane snapshot/connectivity RPCs and task-router directory helpers without exposing raw protobuf responses.
- Keep queue value serialization local to `queue.rs`; do not change global pickle semantics without evidence.
- Keep proxy lifecycle/admin RPCs unwrapped until the product-facing SDK policy expands beyond lookup/list.
- Maintain deterministic offline unit tests for SDK behavior.
