# AGENTS.md

Context for AI coding agents working on the `modal-rs` SDK crate.

## Project overview

Unofficial Rust SDK for Modal, implemented as ergonomic wrappers around the Modal gRPC API.

## Repository structure

```text
modal-rs/
├── crates/modal-rs/          # Main SDK library (this crate)
│   ├── build.rs              # Protobuf compilation (tonic-prost-build)
│   ├── Cargo.toml
│   └── src/
│       ├── lib.rs            # Public exports
│       ├── client.rs         # ModalClient + namespaced services
│       ├── app.rs            # App abstraction
│       ├── image.rs          # Image abstraction
│       ├── secret.rs         # Secret abstraction
│       ├── volume.rs         # Volume abstraction
│       ├── sandbox.rs        # Sandbox abstraction + exec via command router
│       ├── api.proto         # Modal control-plane gRPC definitions
│       ├── task_command_router.proto # Task command router gRPC definitions
│       └── utils/config.rs   # Modal config/profile resolution
├── tasks/                    # Parity roadmap + references
└── adrs/                     # Design decisions
```

## Key patterns

### Cross-SDK references

Use other Modal SDKs as behavioral references:

- Python: `gh://modal-labs/modal-client`
- Go: `gh://modal-labs/libmodal/modal-go`
- JS: `gh://modal-labs/libmodal/modal-js`

The parity roadmap and cross-SDK notes live in `tasks/ROADMAP.md` and `tasks/resources/`.

### Options pattern

Prefer builder-style option structs with `Default`:

```rust
#[derive(Debug, Clone, Default)]
pub struct AppOptions {
    pub create_if_missing: bool,
}

impl AppOptions {
    pub fn create_if_missing() -> Self {
        Self { create_if_missing: true }
    }
}
```

### Modal config resolution

`ModalClient::connect()` resolves configuration using the same precedence rules as libmodal-go / libmodal-js:

- `MODAL_CONFIG_PATH` overrides the config file path.
- `MODAL_PROFILE` selects a profile; otherwise the first profile with `active = true` is used.
- Environment variable overrides (highest precedence):
  - `MODAL_SERVER_URL`, `MODAL_TOKEN_ID`, `MODAL_TOKEN_SECRET`
  - `MODAL_ENVIRONMENT`, `MODAL_IMAGE_BUILDER_VERSION`, `MODAL_LOGLEVEL`
  - `MODAL_TASK_COMMAND_ROUTER_INSECURE` (JS parity)

### Sandbox exec via Task Command Router

- Fetch the sandbox task ID via `SandboxGetTaskId` (`wait_until_ready=true`).
- Call `TaskGetCommandRouterAccess` to obtain the command router URL + JWT.
- Connect a `TaskCommandRouter` gRPC client with `Authorization: Bearer <jwt>`.
- Execute via `TaskExecStart`, stream stdout/stderr with `TaskExecStdioRead`, and wait with `TaskExecWait`.
- If `task_command_router_insecure` is enabled, the command router connection is forced to HTTP (no TLS).

### Volumes

- Go/JS mount volumes with `allowBackgroundCommits = true` by default.
- `Volume::read_only()` returns a clone that will mount read-only when attached via
  `SandboxOptions::with_volume`.
- `VolumeService::ephemeral` creates a nameless ephemeral volume and starts a heartbeat loop
  (`VolumeHeartbeat`). Call `Volume::close_ephemeral()` to stop the heartbeat and delete the
  volume server-side.
- V2 helpers use `VolumePutFiles2` / `VolumeGetFile2` / `VolumeCopyFiles2` and reject v1 volumes.

### Images

- Image builder methods should support extending from existing image IDs (`Image::from_id`) in
  addition to registry tags; when a base image ID is present, it is used for the first layer.
- When using `RUN bash -lc ...` in Dockerfile commands, prefer single-quoted payloads or exec-form
  (`RUN ["bash","-lc","..."]`) to prevent `/bin/sh` from expanding `$vars`/`$(...)` before Bash runs.

### Dicts & Pickle

- Modal Dicts use Python pickle for serialization.
- `crates/modal-rs/src/pickle.rs` provides `serde-pickle` wrappers (Protocol 2/3) and a manual
  Protocol 4 string encoder.
- Dict keys MUST be encoded using Protocol 4 (`pickle::encode_string_proto4`) to match Python's
  exact byte output for key lookup compatibility.
- Dict values are encoded using Protocol 2 (compatible with Python decoding).
- Raw byte access is available via `get_raw`/`put_raw` for advanced interop.

### Client headers + auth token manager parity (Go/JS)

Go/JS send additional headers on *every* gRPC request and maintain a short-lived auth token:

- Always set:
  - `x-modal-client-type`
  - `x-modal-client-version` (Go/JS mimic a Python client version)
  - `x-modal-libmodal-version` (e.g. `modal-rs/<crate-version>`)
  - `x-modal-token-id`, `x-modal-token-secret`
- Also set `x-modal-auth-token`, fetched via `AuthTokenGet` and refreshed before expiry.
  - Do not attach `x-modal-auth-token` to the `AuthTokenGet` request (avoid deadlock).
- Unary retries should inject `x-idempotency-key` and `x-retry-attempt`/`x-retry-delay` and avoid
  retrying streaming RPCs.

### Output/log streaming parity (Python enable_output)

- Python uses `modal.enable_output(show_progress=True, show_timestamps=False)` to flip a global
  output gate and (when `show_progress` is true) instantiate a Rich-based `OutputManager`.
- Log/progress streaming is enabled only when an `OutputManager` exists; `--quiet` sets
  `show_progress=False`, which disables output rendering and disallows interactive mode.
- App logs are streamed via `AppGetLogs` and image build output uses the same output manager
  (errors include a hint to call `modal.enable_output()` when disabled).
- Timestamped log lines are controlled by `show_timestamps`.
- Python logger config supports `MODAL_LOGLEVEL`, `MODAL_LOG_FORMAT`, `MODAL_LOG_PATTERN`, and
  `MODAL_LOGS_TIMEOUT` (shutdown drain timeout).

- modal-rs now exposes a global output gate via `output::enable_output` (re-exported at crate root)
  and `output::write_output` for log streaming; CLI `--verbose` enables it and `sandbox create`
  streams logs to stdout.

## Next steps

- Implement the auth token manager + standard request headers (roadmap: CLT-003).
- Add queues parity (roadmap: QUE-001/QUE-002).
- Implement image registry auth config helpers (roadmap: IMG-002).

## Testing

```bash
cargo test -p modal-rs
```

Keep unit tests deterministic/offline where possible. Integration tests that require real Modal
credentials should be gated behind a feature flag or marked `#[ignore]`.
