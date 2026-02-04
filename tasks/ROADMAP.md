# Modal Rust SDK Parity Roadmap (libmodal-go + libmodal-js)

Last updated: 2026-02-03

Legend: [x] done, [~] in progress, [ ] not started

## Parity Definition

**Goal:** `crates/modal-rs` reaches feature parity with:

- Go SDK: `gh://modal-labs/libmodal/modal-go`
- JS SDK: `gh://modal-labs/libmodal/modal-js`

Python (`gh://modal-labs/modal-client`) and Modal docs are used for semantics when Go/JS omit details,
but parity is measured against Go/JS. (See [ref: R-DOC-SDK-JS-GO].)

## Reference Index (Read This First)

See `tasks/resources/INDEX.md` for the canonical list of reference IDs used below.

Primary references:
- [ref: R-JS-EXPORTS] `tasks/resources/libmodal-js.md`
- [ref: R-GO-OVERVIEW] `tasks/resources/libmodal-go.md`
- [ref: R-CLIENT-PARITY] `tasks/resources/client-parity.md`
- [ref: R-ERRORS-PARITY] `tasks/resources/errors-parity.md`
- [ref: R-SANDBOX-PARITY] `tasks/resources/sandbox-parity.md`
- [ref: R-FUNCTIONS-PARITY] `tasks/resources/functions-parity.md`
- [ref: R-DICTS-PARITY] `tasks/resources/dicts-parity.md`
- [ref: R-QUEUES-PARITY] `tasks/resources/queues-parity.md`
- [ref: R-VOLUMES-PARITY] `tasks/resources/volumes-parity.md`
- [ref: R-CLS-PARITY] `tasks/resources/cls-parity.md`
- [ref: R-IMAGES-PARITY] `tasks/resources/images-parity.md`
- [ref: R-RETRIES-PARITY] `tasks/resources/retries-parity.md`
- [ref: R-DOC-SDK-JS-GO] `tasks/resources/modal-docs.md` + `modal/references/core/062-sdk-javascript-go.md`
- [ref: R-DOC-SANDBOX] `tasks/resources/modal-docs.md` + `modal/references/core/019-023-*.md`
- [ref: R-PY-NOTES] `tasks/resources/modal-python-notes.md`

## API Surface Index (Where To Look)

The items below point you to the right part of this roadmap *and* the right reference notes.

- Client/config/auth/transport: `M0` (`CLT-*`) + `ERR-001`. [ref: R-CLIENT-PARITY], [ref: R-ERRORS-PARITY]
- Apps: `APP-*`. [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW]
- Images: `IMG-*`. [ref: R-IMAGES-PARITY], [ref: R-DOC-IMAGES]
- Secrets: `SEC-*`. [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW], [ref: R-DOC-SECRETS]
- Volumes: `VOL-*`. [ref: R-VOLUMES-PARITY], [ref: R-DOC-VOLUMES], [ref: R-PY-NOTES]
- Dicts: `DCT-*`. [ref: R-DICTS-PARITY], [ref: R-DOC-DICTS]
- Queues: `QUE-*`. [ref: R-QUEUES-PARITY], [ref: R-DOC-QUEUES]
- Cloud bucket mounts: `CBT-*`. [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW], [ref: R-DOC-CLOUD-BUCKETS]
- Proxies: `PRX-*`. [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW], [ref: R-DOC-TUNNELS-PROXY]
- Sandboxes: `SAN-*` + `SFS-*` + `STRM-*` + `TCR-*`. [ref: R-SANDBOX-PARITY], [ref: R-DOC-SANDBOX]
- Functions/Invocation/FunctionCall: `FUN-*` + `SER-*` + `INV-*` + `FCALL-*`. [ref: R-FUNCTIONS-PARITY], [ref: R-DOC-DEPLOY]
- Cls: `CLS-*` + retry policy `RTY-*`. [ref: R-CLS-PARITY], [ref: R-RETRIES-PARITY]

## Current State (Rust SDK)

Implemented already (not exhaustive):
- Apps: `AppService::from_name`, `AppService::create` and `ModalClient::get_or_create_app`. `crates/modal-rs/src/app.rs`, `crates/modal-rs/src/client.rs`
- Images: layered dockerfile commands build + build streaming + GPU parsing + builder version override. `crates/modal-rs/src/image.rs`, `crates/modal-rs/src/client.rs`
- Secrets: `from_name`, `from_map` (ephemeral), `delete`, `list`, env merge helper. `crates/modal-rs/src/secret.rs`
- Environments: `EnvironmentService::list` + `EnvironmentInfo` mapping. `crates/modal-rs/src/environment.rs`
- Sandboxes: create/from_id/from_name/terminate; exec through Task Command Router; basic sandbox options (env/secrets/workdir/idle timeout/volumes). `crates/modal-rs/src/sandbox.rs`
- Volumes: from_name/create/list/delete + v2 upload/download/copy helpers (extra beyond Go/JS), and volume version tracking for v2 gating. `crates/modal-rs/src/volume.rs`

## Milestones (Recommended Execution Order)

- M0: Client foundation parity (config/auth/retries/errors/logging)
- M1: Storage + core objects parity (secrets/volumes/queues/cloud bucket mounts/proxy/images/apps)
- M2: Sandbox parity (create options + validation, list/wait/logs/tunnels/snapshots/filesystem)
- M3: Functions + FunctionCall + Invocation parity (remote/spawn/map, outputs, input-plane)
- M4: Cls parity (parameter binding + runtime overrides) + polish

---

## Now — Usability (Priority Order)

1) **CLI-IMG-001** Build images in `modalrs` and output image IDs for sandbox creation.
2) **CLI-SAN-001** Allow unnamed sandboxes; keep ID-only workflow.
3) **CLI-SAN-002** Expose encrypted/unencrypted ports + timeout/idle_timeout flags on `modalrs sandbox create`.
4) **CLI-VOL-001** Recursive volume download (mirror volume contents locally).
5) **CLI-SEC-001** Secret update/upsert in `modalrs`.
6) **TUI-001** TUI volume file actions (copy/download).

---

## M0 — Client / Config / Logging / Errors / Retries

- [x] CLT-001 Config/profile resolution parity (Go/JS). Files: `crates/modal-rs/src/utils/config.rs`, `crates/modal-rs/src/client.rs`. DoD:
  - Support `MODAL_CONFIG_PATH` override.
  - Support `MODAL_PROFILE`; otherwise choose the first profile with `active=true`.
  - Support env var overrides (Go/JS): `MODAL_SERVER_URL`, `MODAL_TOKEN_ID`, `MODAL_TOKEN_SECRET`, `MODAL_ENVIRONMENT`, `MODAL_IMAGE_BUILDER_VERSION`, `MODAL_LOGLEVEL`.
  - Parse profile fields: `server_url`, `token_id`, `token_secret`, `environment`, `image_builder_version`, `loglevel`.
  - JS parity: support `task_command_router_insecure` field and `MODAL_TASK_COMMAND_ROUTER_INSECURE`.
  - [ref: R-CLIENT-PARITY], [ref: R-GO-OVERVIEW], [ref: R-JS-EXPORTS]

- [ ] CLT-002 Client constructor/options parity (Go/JS). Files: `crates/modal-rs/src/client.rs`. DoD:
  - Add a `ModalClientParams`/`ClientParams` options struct similar to Go/JS:
    - override token id/secret, environment, endpoint/server_url
    - per-call timeout default (JS `timeoutMs`)
    - max retries default (JS `maxRetries`)
    - logger injection and/or log level override
    - test-only injection of control-plane client/connection (for deterministic unit tests)
    - optional custom interceptors/middleware (Go/JS allow extra interceptors/middleware)
  - Add `ModalClient::close()` that stops background tasks (auth refresh, heartbeats) and closes channels.
  - [ref: R-CLIENT-PARITY], [ref: R-GO-OVERVIEW], [ref: R-JS-EXPORTS]

- [ ] CLT-003 Request metadata + auth token manager parity (Go/JS). Files: `crates/modal-rs/src/client.rs` (+ new `auth_token_manager.rs` if needed). DoD:
  - Inject the same standard headers as Go/JS:
    - `x-modal-client-type`
    - `x-modal-client-version` (Go/JS mimic a Python client version)
    - `x-modal-libmodal-version` (e.g. `modal-rs/<crate-version>`)
    - `x-modal-token-id`, `x-modal-token-secret`
    - `x-modal-auth-token` (fetched via `AuthTokenGet`, refreshed before expiry)
  - Ensure `AuthTokenGet` requests do not attempt to use `x-modal-auth-token` (avoid deadlock).
  - [ref: R-CLIENT-PARITY]

- [ ] CLT-004 Client-side unary retries + timeouts parity. Files: `crates/modal-rs/src/client.rs` (+ new `grpc_middleware.rs`/`client_retries.rs`). DoD:
  - Add unary retry helper/middleware (no retries for streaming calls) with retryable codes matching Go/JS.
  - Add per-call timeout support equivalent to JS `timeoutMs` (map to tonic deadline / cancel).
  - Inject idempotency + retry metadata for retry attempts:
    - `x-idempotency-key` (one per logical call)
    - `x-retry-attempt`
    - `x-retry-delay`
  - [ref: R-CLIENT-PARITY], [ref: R-DOC-RETRIES]

- [ ] CLT-005 Structured logging + log level precedence parity. Files: `crates/modal-rs/src/client.rs` (+ new `logger.rs` if needed). DoD:
  - Respect `MODAL_LOGLEVEL` and config profile loglevel (Go/JS precedence: env var > profile > default).
  - Avoid noisy defaults.
  - [ref: R-CLIENT-PARITY]

- [ ] CLT-006 gRPC transport limits parity. Files: `crates/modal-rs/src/client.rs`. DoD:
  - Set/validate message size limits + HTTP2 window settings to support large payloads (matching Go/JS/Python defaults as closely as tonic allows).
  - [ref: R-CLIENT-PARITY]

- [ ] ERR-001 Typed error taxonomy parity. Files: `crates/modal-rs/src/error.rs` (+ new error types). DoD:
  - Add typed errors analogous to Go/JS:
    - FunctionTimeoutError
    - RemoteError
    - InternalFailure
    - ExecutionError (Go-only, optional)
    - NotFoundError
    - AlreadyExistsError
    - InvalidError
    - QueueEmptyError
    - QueueFullError
    - SandboxTimeoutError
    - SandboxFilesystemError
  - Map tonic status codes and Modal-specific messages into typed errors.
  - Keep `Error` as a top-level enum, but allow extracting typed semantics.
  - Include message-based fallbacks (e.g. "Secret is missing key", "Could not find image with ID").
  - [ref: R-ERRORS-PARITY], [ref: R-GO-OVERVIEW], [ref: R-JS-EXPORTS]

---

## M1 — Core Resources Parity

### Apps

- [x] APP-001 App lookup/create. Files: `crates/modal-rs/src/app.rs`, `crates/modal-rs/src/client.rs`. DoD: match Go/JS `apps.fromName` behavior (create_if_missing gate). [ref: R-GO-OVERVIEW], [ref: R-JS-EXPORTS]

### Images

- [x] IMG-001 Image layered build + GPU parse + streaming. Files: `crates/modal-rs/src/image.rs`. DoD: build layers via ImageGetOrCreate + ImageJoinStreaming. [ref: R-IMAGES-PARITY], [ref: R-DOC-IMAGES]

- [ ] IMG-002 Image registry auth configs parity. Files: `crates/modal-rs/src/image.rs`. DoD:
  - `ImageService::from_registry(tag, secret?)`
  - `ImageService::from_aws_ecr(tag, secret)`
  - `ImageService::from_gcp_artifact_registry(tag, secret)`
  - Ensure `ImageRegistryConfig` is set correctly for builds.
  - [ref: R-IMAGES-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW], [ref: R-DOC-IMAGES]

- [x] IMG-003 Image delete parity. Files: `crates/modal-rs/src/image.rs`. DoD:
  - `ImageService::delete(image_id)` with NotFound mapping.
  - [ref: R-IMAGES-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW]

- [x] IMG-004 Image builder chainable methods (run_commands/apt_install/env/workdir/entrypoint/cmd/shell). Files: `crates/modal-rs/src/image.rs`. DoD:
  - Provide chainable helpers for common Dockerfile-style actions.
  - Reuse `ImageDockerfileCommandsOptions` for “_with” variants.
  - Add rustdoc example + unit tests for generated Dockerfile commands.
  - Support extending from existing image IDs via `Image::from_id`.

- [ ] IMG-005 Image builder local context + add_local_* parity. Files: `crates/modal-rs/src/image.rs`. DoD:
  - Support context files/mounts + dockerignore-style excludes.
  - Add `from_dockerfile` and `add_local_file`/`add_local_dir` helpers.

- [ ] IMG-006 Image build helpers parity (pip/uv/micromamba). Files: `crates/modal-rs/src/image.rs`. DoD:
  - `pip_install`, `uv_pip_install`, `micromamba` + `micromamba_install`.

- [ ] IMG-007 Image build-function parity. Files: `crates/modal-rs/src/image.rs`. DoD:
  - Add `run_function`-style image build steps.

- [x] IMG-008 Agent image helpers + alias resolution. Files: `crates/modal-rs/src/agent_images.rs`, `modalrs/src/commands/image.rs`, `modalrs/src/commands/sandbox.rs`. DoD:
  - Build/get/set agent images with stored IDs in `image-config` dict.
  - Allow `modalrs sandbox create --image <alias>` for agent images (auto-build if missing).

### Secrets

- [x] SEC-001 Secret from name/map/delete + env merge. Files: `crates/modal-rs/src/secret.rs`. DoD: supports ephemeral secret creation and sandbox merge. [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW]

- [x] SEC-002 Required-keys error mapping parity. Files: `crates/modal-rs/src/secret.rs`. DoD:
  - When required keys are missing, map server response to a NotFound-style error (Go/JS treat “missing key” as NotFound).
  - Add unit tests for mapping.
  - [ref: R-ERRORS-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW], [ref: R-DOC-SECRETS]

- [x] SEC-003 Secrets list helper (extra). Files: `crates/modal-rs/src/secret.rs`. DoD: list returns metadata + pagination.

### Volumes

- [x] VOL-001 Volume parity surface (Go/JS). Files: `crates/modal-rs/src/volume.rs`. DoD:
  - [x] Implement `VolumeService::from_name` and `VolumeService::delete`.
  - [x] Implement `VolumeService::ephemeral`.
  - [x] Implement `Volume::read_only()`/`Volume::is_read_only()` style toggles.
  - [x] Implement `close_ephemeral()` semantics that stops heartbeat background task.
  - [x] Ensure sandbox mounts encode `read_only` and default `allow_background_commits` like Go/JS.
  - [ref: R-VOLUMES-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW], [ref: R-DOC-VOLUMES]

- [x] VOL-EXTRA-001 v2 upload/download/copy (Python-parity extra). Files: `crates/modal-rs/src/volume.rs`. DoD:
  - Upload via `VolumePutFiles2` + HTTP PUT; download via `VolumeGetFile2` URLs; copy via `VolumeCopyFiles2`.
  - Fail fast on v1 volumes with clear guidance. [ref: R-PY-NOTES]

- [x] VOL-EXTRA-002 Volume file removal (v1 + v2). Files: `crates/modal-rs/src/volume.rs`. DoD:
  - Add a `remove_file` API that calls `VolumeRemoveFile` / `VolumeRemoveFile2` based on volume version.
  - Support `recursive` deletes.
  - Map NotFound-style cases into a typed error when possible. [ref: R-VOLUMES-PARITY], [ref: R-ERRORS-PARITY], [ref: R-DOC-VOLUMES]

### CLI / TUI

- [x] CLI-IMG-001 Build images via `modalrs image build`. Files: `modalctl/src/commands/image.rs` (new), `modalctl/src/main.rs`, `modalctl/src/cli_tests.rs`. DoD:
  - Build an image from a Dockerfile/context and print the resulting image ID.
  - Allow using the returned image ID with `modalrs sandbox create --image`.

- [x] CLI-SAN-001 Unnamed sandbox create. Files: `modalctl/src/commands/sandbox.rs`, `modalctl/src/cli_tests.rs`. DoD:
  - `modalrs sandbox create` no longer requires a positional name.
  - When name is omitted, create a sandbox with no name (ID-only workflow).

- [x] CLI-SAN-002 Sandbox create ports + timeouts. Files: `modalctl/src/commands/sandbox.rs`, `modalctl/src/cli_tests.rs`. DoD:
  - Support encrypted ports and unencrypted ports (separate flags).
  - Add `--idle-timeout` (seconds) in addition to `--timeout`.

- [x] CLI-VOL-001 Recursive volume download. Files: `modalctl/src/commands/volume.rs`, `modalctl/src/cli_tests.rs`. DoD:
  - Add a recursive download option that mirrors a volume directory locally.

- [x] CLI-SEC-001 Secret update/upsert. Files: `modalctl/src/commands/secret.rs`, `crates/modal-rs/src/secret.rs` (if needed), `modalctl/src/cli_tests.rs`. DoD:
  - Update/overwrite a named secret from env/map inputs.
  - Explicitly document overwrite behavior (e.g., `--overwrite` or a dedicated `update` subcommand).

- [x] TUI-001 TUI volume file actions (copy/download). Files: `modalctl/src/tui/{app,backend,ui}.rs`. DoD:
  - User story: as a user I want to be able to either copy the contents of a file when I'm using the TUI or download it.
  - When a file is selected, offer: copy to clipboard (macOS via `pbcopy`) or download.
  - When a directory is selected, offer: download recursively, mirroring the directory tree locally.
  - Ensure prompts/footers reflect the new actions and errors are surfaced in the status line.

### Dicts

- [~] DCT-001 Dict service + ephemeral. Files: `crates/modal-rs/src/dict.rs`, `crates/modal-rs/src/client.rs`. DoD:
  - Implemented: `DictService::from_name`, `DictService::create` (via get-or-create), `DictService::list`, `DictService::delete` (allow_missing via name lookup).
  - Missing: `DictService::ephemeral`, heartbeat manager for ephemeral dicts.
  - [ref: R-DICTS-PARITY], [ref: R-DOC-DICTS]

- [~] DCT-002 Dict operations parity. Files: `crates/modal-rs/src/dict.rs`. DoD:
- [~] DCT-002 Dict operations parity. Files: `crates/modal-rs/src/dict.rs`, `crates/modal-rs/src/pickle.rs`. DoD:
  - Implemented: `get`, `update/put`, `pop`, `clear`, `len`, `contains`, items-style contents streaming, pickle encoding for Python SDK compatibility (Protocol 4 for keys), `get_raw`/`put_raw`/`update_raw` for raw bytes access.
  - Missing: keys-only/values-only streaming helpers.
  - [ref: R-DICTS-PARITY], [ref: R-DOC-DICTS]

### Queues

- [ ] QUE-001 Queue service + ephemeral. Files: `crates/modal-rs/src/queue.rs` (new), `crates/modal-rs/src/client.rs`. DoD:
  - `QueueService::from_name`, `QueueService::ephemeral`, `QueueService::delete` (allow_missing).
  - Heartbeat manager for ephemeral queue.
  - [ref: R-QUEUES-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW], [ref: R-DOC-QUEUES]

- [ ] QUE-002 Queue operations parity. Files: `crates/modal-rs/src/queue.rs`. DoD:
  - Value encoding/decoding parity: use Python pickle (Go/JS do).
  - `Queue::put`, `put_many`, `get`, `get_many`, `clear`, `len`, `iterate` (async stream/iterator).
  - Implement `get/get_many` polling loop + `QueueEmptyError` timeout semantics.
  - Implement `put/put_many` backoff loop on `RESOURCE_EXHAUSTED` + `QueueFullError` timeout semantics.
  - Partition TTL default (24h) and partition validation (1-64 bytes).
  - Typed errors for QueueEmpty/QueueFull timeouts.
  - [ref: R-QUEUES-PARITY], [ref: R-ERRORS-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW], [ref: R-DOC-QUEUES]

### CloudBucketMounts (Mount Config Objects)

- [ ] CBT-001 CloudBucketMount config object parity + toProto. Files: `crates/modal-rs/src/cloud_bucket_mount.rs` (new). DoD:
  - Create mount config with secret/readOnly/requesterPays/bucketEndpointUrl/keyPrefix/oidc role arn; auto-detect bucket type (S3/R2/GCP) from endpoint URL.
  - `CloudBucketMount::to_proto(mount_path)` helper.
  - [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW], [ref: R-DOC-CLOUD-BUCKETS]

### Proxy

- [ ] PRX-001 Proxy lookup parity. Files: `crates/modal-rs/src/proxy.rs` (new), `crates/modal-rs/src/client.rs`. DoD:
  - `ProxyService::from_name` + typed NotFound mapping.
  - [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW], [ref: R-DOC-TUNNELS-PROXY]

---

## M2 — Sandboxes Parity

- [x] SAN-001 Create/from_id/from_name/terminate baseline. Files: `crates/modal-rs/src/sandbox.rs`.

- [~] SAN-002 SandboxCreate options parity + validation. Files: `crates/modal-rs/src/sandbox.rs`. DoD:
  - Match Go/JS `SandboxCreateParams` fields: cpu/cpu_limit/memory/memory_limit/gpu, timeout/idle timeout (seconds only), workdir absolute, command, env+secrets merge, volume mounts, cloud bucket mounts, PTY, ports (encrypted/h2/unencrypted), block network vs cidr allowlist, cloud/regions placement, verbose, proxy, name, experimental options.
  - Validate constraints (e.g., block_network vs allowlist, timeout whole seconds).
  - [x] Support `name` on create (maps to `Sandbox.name`).
  - [ref: R-SANDBOX-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW], [ref: R-DOC-SANDBOX]

- [x] SAN-003 Sandbox list parity. Files: `crates/modal-rs/src/sandbox.rs`. DoD:
  - Provide a list API with pagination or streaming that maps to Go/JS list behavior.
  - [ref: R-SANDBOX-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW]

- [x] SAN-004 Sandbox wait parity. Files: `crates/modal-rs/src/sandbox.rs`. DoD:
  - `Sandbox::wait()` returns exit code; supports timeout; map timeout to typed SandboxTimeout error.
  - [ref: R-SANDBOX-PARITY], [ref: R-ERRORS-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW]

- [x] SAN-004A Sandbox stdio (stdin writer + stdout/stderr log streams) parity. Files: `crates/modal-rs/src/sandbox.rs` (+ new `streams.rs`). DoD:
  - Expose sandbox `stdin` (write + close/EOF) via `SandboxStdinWrite`.
  - Expose sandbox `stdout`/`stderr` log streams via `SandboxGetLogs` with `last_entry_id` resume and timeout polling.
  - Support ignore/pipe behaviors matching Go/JS defaults.
  - [ref: R-SANDBOX-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW]

- [ ] SAN-005 Sandbox tunnels parity. Files: `crates/modal-rs/src/sandbox.rs`. DoD:
  - `Sandbox::tunnels(timeout)` maps `SandboxGetTunnels` result into tunnel objects (host/port and unencrypted equivalents).
  - [ref: R-SANDBOX-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW], [ref: R-DOC-TUNNELS-PROXY]

- [ ] SAN-006 Snapshot filesystem parity. Files: `crates/modal-rs/src/sandbox.rs`. DoD:
  - `Sandbox::snapshot_filesystem(timeout)` uses `SandboxSnapshotFs` and returns an `Image` handle.
  - [ref: R-SANDBOX-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW], [ref: R-DOC-SANDBOX]

- [ ] SAN-007 Sandbox connect token parity. Files: `crates/modal-rs/src/sandbox.rs`. DoD:
  - `Sandbox::create_connect_token(user_metadata?)` calls `SandboxCreateConnectToken` and returns URL + token.
  - [ref: R-SANDBOX-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW]

- [ ] SAN-008 Sandbox tags parity (optional but in JS). Files: `crates/modal-rs/src/sandbox.rs`. DoD:
  - tags get/set via `SandboxTagsGet`/`SandboxTagsSet`.
  - [ref: R-SANDBOX-PARITY], [ref: R-JS-EXPORTS]

### Sandbox Exec + ContainerProcess

- [~] SAN-009 ContainerProcess parity for sandbox exec. Files: `crates/modal-rs/src/sandbox.rs` (+ new `streams.rs`). DoD:
  - [x] Add `SandboxExecStream` handle with stdin sender, stdout/stderr streams, and wait handle.
  - [x] Support PTY info on sandbox exec (TaskExecStart `pty_info`).
  - [ ] Expand to full `ContainerProcess`-style API (text/binary readers + structured wait).
  - [ ] Support richer stdio plumbing (pipe/devnull/stderr->stdout) across stream helpers.
  - [ ] Keep a convenience `exec_and_collect` helper (current behavior) if desired.
  - [ref: R-SANDBOX-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW]

### Sandbox Filesystem (ContainerFilesystemExec)

- [x] SFS-001 Sandbox filesystem API wrappers (no Volume required). Files: `crates/modal-rs/src/sandbox_filesystem.rs`, `crates/modal-rs/src/sandbox.rs`. Notes: added filesystem wrapper, helpers, and unit tests. DoD:
  - Implement the `ContainerFilesystemExec` + `ContainerFilesystemExecGetOutput` flow with retries (timeout=55, ~10 retries for retryable gRPC errors).
  - Expose a `SandboxFile` handle:
    - `read(n?)`, `write(bytes)`, `flush()`, `close()`, `seek(offset, whence)`
    - Modes: `"r"`, `"w"`, `"a"`, `"r+"`, `"w+"`, `"a+"` (match Go/JS/Node-style).
  - Expose directory helpers (needed by `modalrs` sandbox file transfer):
    - `ls(path)` parses JSON output `{"paths":[...]}`
    - `mkdir(path, parents)`
    - `rm(path, recursive)`
  - Map `FilesystemRuntimeOutputBatch.error` (`SystemErrorMessage{ error_code, error_message }`) into Rust errors (include the error_code).
  - [ref: R-SANDBOX-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW], [ref: R-DOC-SANDBOX]

- [ ] SFS-002 Experimental mount image + snapshot directory parity (Task Command Router). Files: `crates/modal-rs/src/sandbox.rs` and task command router client. DoD:
  - `experimental_mount_image(path, image?)` -> `TaskMountDirectory`.
  - `snapshot_directory(path)` -> `TaskSnapshotDirectory` returning new `Image`.
  - [ref: R-SANDBOX-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW]

---

## M3 — Functions / FunctionCall / Invocation Parity

### Function Lookup + Basic Calls

- [ ] FUN-001 FunctionService.from_name parity. Files: `crates/modal-rs/src/function.rs` (new), `crates/modal-rs/src/client.rs`. DoD:
  - Lookup by `(app_name, function_name)` and reject `cls.method` lookups (JS instructs to use Cls).
  - Expose `Function` handle with metadata (web URL, input plane URL, supported formats).
  - [ref: R-FUNCTIONS-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW], [ref: R-DOC-DEPLOY]

- [ ] FUN-002 Function.remote + spawn parity. Files: `crates/modal-rs/src/function.rs`, `crates/modal-rs/src/invocation.rs`. DoD:
  - Support sync invocation (`remote`) returning decoded output.
  - Support async invocation (`spawn`) returning `FunctionCall` handle.
  - Enforce webhook functions cannot be invoked via remote/spawn; return Invalid error with web url guidance.
  - [ref: R-FUNCTIONS-PARITY], [ref: R-ERRORS-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW]

- [ ] FUN-003 Function stats + autoscaler update parity. Files: `crates/modal-rs/src/function.rs`. DoD:
  - `get_current_stats` (backlog, num runners).
  - `update_autoscaler` (min/max/buffer/scaledown window).
  - [ref: R-FUNCTIONS-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW]

### Serialization / Formats / Blobs

- [ ] SER-001 CBOR encoding parity. Files: `crates/modal-rs/src/serialization.rs` (new). DoD:
  - Encode `[args, kwargs]` as CBOR compatible with Go/JS (including time support if required).
  - [ref: R-FUNCTIONS-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW]

- [ ] SER-002 Python pickle compatibility parity (needed by Go/JS). Files: `crates/modal-rs/src/pickle.rs` (new). DoD:
- [~] SER-002 Python pickle compatibility parity (needed by Go/JS). Files: `crates/modal-rs/src/pickle.rs`. DoD:
  - Implemented: encode/decode basic types via `serde-pickle`, Protocol 4 string encoding for Dict key lookup, decode works for all protocols.
  - Missing: full CBOR integration for function invocations.
  - [ref: R-FUNCTIONS-PARITY], [ref: R-QUEUES-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW]

- [ ] SER-003 Large argument payload path (blob upload) parity. Files: `crates/modal-rs/src/blob.rs` (new), `crates/modal-rs/src/function.rs`. DoD:
  - When payload exceeds threshold (2MiB in JS), upload blob and pass blob id instead of inline data.
  - [ref: R-FUNCTIONS-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW], [ref: R-DOC-DEPLOY]

### Invocation + Map

- [ ] INV-001 Invocation abstraction parity. Files: `crates/modal-rs/src/invocation.rs` (new). DoD:
  - Control-plane invocation and (when `input_plane_url` present) input-plane invocation.
  - Await outputs, handle retries for internal failures (system retry count).
  - [ref: R-FUNCTIONS-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW]

- [ ] INV-002 Map/parallel invocation parity. Files: `crates/modal-rs/src/invocation.rs`. DoD:
  - Implement `Function.map`-like support using `FunctionMap`, `MapStartOrContinue`, `MapAwait`, `MapCheckInputs`.
  - Provide streaming of outputs and backpressure.
  - [ref: R-FUNCTIONS-PARITY], [ref: R-GO-OVERVIEW], [ref: R-JS-EXPORTS]

### FunctionCall

- [ ] FCALL-001 FunctionCall handle + services parity. Files: `crates/modal-rs/src/function_call.rs` (new). DoD:
  - `FunctionCallService::get`, `cancel`, and output fetching/awaiting.
  - Output decoding using supported formats and error mapping.
  - [ref: R-FUNCTIONS-PARITY], [ref: R-ERRORS-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW]

---

## M4 — Cls (Classes) Parity

- [ ] RTY-001 Retries policy object parity (Go/JS `Retries`). Files: `crates/modal-rs/src/retries.rs` (new), `crates/modal-rs/src/lib.rs`. DoD:
  - Provide an exported `Retries` type with the same defaults and validation bounds as Go/JS.
  - Provide a "shorthand retries count" constructor equivalent to JS `parseRetries(number)`.
  - Wire `Retries` into `Cls` runtime overrides (and any function options that accept retry policies).
  - [ref: R-RETRIES-PARITY], [ref: R-DOC-RETRIES]

- [ ] CLS-001 ClsService.from_name parity. Files: `crates/modal-rs/src/cls.rs` (new), `crates/modal-rs/src/client.rs`. DoD:
  - Lookup `${ClsName}.*` function tag and parse class parameter schema.
  - [ref: R-CLS-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW]

- [ ] CLS-002 Parameter binding + instance methods parity. Files: `crates/modal-rs/src/cls.rs`. DoD:
  - Encode parameter set deterministically (sorted by name).
  - Call `FunctionBindParams` to get bound function id.
  - Create `ClsInstance` exposing methods as `Function` handles.
  - [ref: R-CLS-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW]

- [ ] CLS-003 Runtime overrides parity. Files: `crates/modal-rs/src/cls.rs`, `crates/modal-rs/src/retries.rs`. DoD:
  - `with_options` for resources/env/secrets/volumes/retries/autoscaler/timeout.
  - `with_concurrency` and `with_batching` behavior.
  - [ref: R-CLS-PARITY], [ref: R-RETRIES-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW]

---

## Cross-Cutting: Streams + Task Command Router Client

- [ ] STRM-001 Stream abstractions parity. Files: `crates/modal-rs/src/streams.rs` (new). DoD:
  - Provide `ReadStream` and `WriteStream` wrappers for async stdio and logs.
  - Support text/binary modes with line-buffering where applicable.
  - [ref: R-SANDBOX-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW]

- [ ] TCR-001 TaskCommandRouter client helper parity. Files: `crates/modal-rs/src/task_command_router_client.rs` (new). DoD:
  - Wrap Task Command Router RPCs with retries and offset-based resume for stdio streams.
  - Handle JWT refresh on UNAUTHENTICATED (fetch new access token via control plane).
  - [ref: R-CLIENT-PARITY], [ref: R-SANDBOX-PARITY], [ref: R-JS-EXPORTS], [ref: R-GO-OVERVIEW]

---

## Non-Parity Extras (Optional)

These are Python-SDK or docs-level features not required for Go/JS parity, but may be valuable later:

- Dicts service (docs: `core/040-dicts.md`) [ref: R-DOC-DICTS]
- Deployments management and web endpoint creation [ref: R-DOC-WEB], [ref: R-DOC-DEPLOY]
- Advanced Volume v1 upload/download parity [ref: R-PY-NOTES]

---

## JS Legacy / Deprecated Exports (Optional)

libmodal-js exports some legacy APIs for backwards compatibility (marked `@deprecated` in JS).
They are not required for the core Go/JS feature parity target, but documenting them here
helps avoid "missing export" surprises when comparing surfaces.

- [ ] LEG-001 Default client singleton helpers (JS). Files: `crates/modal-rs/src/default_client.rs` (new), `crates/modal-rs/src/lib.rs`. DoD:
  - Provide a lazily-initialized global `ModalClient` similar to JS `getDefaultClient()`.
  - Provide `initialize_client(...)` and `close_default_client()` equivalents (deprecated).
  - [ref: R-CLIENT-PARITY], [ref: R-JS-EXPORTS]

- [ ] LEG-002 Deprecated static helpers on resource types (JS). Files: `crates/modal-rs/src/{app,image,secret,volume,queue,cls}.rs`. DoD:
  - Add deprecated associated fns (Rust `#[deprecated]`) that delegate to the default client service:
    - `App::lookup`, `Secret::from_name`, `Volume::from_name`, `Queue::lookup`, `Cls::lookup`, `Image::from_id`, etc.
  - [ref: R-JS-EXPORTS]

- [ ] LEG-003 Renamed-parameter guard helper (JS). Files: `crates/modal-rs/src/validation.rs` (new), `crates/modal-rs/src/lib.rs`. DoD:
  - Provide a `check_for_renamed_params` helper similar to JS `checkForRenamedParams` for ergonomic parity in docs/examples.
  - (This is mostly JS-specific; treat as low priority unless you want strict surface parity.)
  - [ref: R-JS-EXPORTS], [ref: R-CLIENT-PARITY]
