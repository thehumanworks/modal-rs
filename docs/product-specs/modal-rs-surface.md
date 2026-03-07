# modal-rs Public Surface Snapshot (0.1.1)

This snapshot reflects the exported SDK surface from `crates/modal-rs/src/lib.rs` at the time of
the `0.1.1` publish.

## Service domains

- Apps: `App`, `AppService`, lifecycle management (`AppInfo`, deploy/publish/history/layout/object/tag helpers), log streaming (`AppLogs*` types)
- Functions: `Function`, `FunctionService`, invocation (`FunctionCall`)
- Images: `Image`, `ImageService`, Dockerfile command options
- Sandboxes: `Sandbox`, `SandboxService`, exec/log/tunnel APIs
- Volumes: `Volume`, `VolumeService`, upload/download/copy/list APIs
- Secrets: `Secret`, `SecretService`
- Dicts: `Dict`, `DictService`
- Environments: `EnvironmentService`, `EnvironmentInfo`, `EnvironmentMetadataInfo`, `EnvironmentUpdateOptions`

## Cross-cutting SDK APIs

- Client/session: `ModalClient`, `AppOptions`
- App enums: `AppDeployVisibility`, `AppState`, `AppStopSource`
- Output gate: `enable_output`, `enable_output_with`, `output_enabled`
- Error model: `Error`, `Result`
- Serialization helpers:
  - CBOR in `cbor`
  - Pickle in `pickle` (including protocol-specific behavior for Dict/function payloads)

## Behavior notes with explicit parity constraints

- App lifecycle management now includes environment-scoped listing, deploy/publish flows, deployment history, tag/object reads and writes, stop, and rollback helpers.
- `AppService::get_objects` defaults `only_class_function = true` to match newer Modal clients that avoid placeholder method functions.
- Environment management now includes create, get-or-create, update, list, and delete helpers.
- Function calls prefer CBOR when supported by metadata and fall back to Pickle.
- Large function payloads move through blob upload (`BlobCreate`) when inline limits are exceeded.
- Dict key encoding uses Pickle protocol 4 for Python compatibility.
- Sandbox exec streams through Task Command Router (`TaskExecStart`/`TaskExecStdioRead`/`TaskExecWait`).

## Out of scope

- `crates/agi` behavior and CLI APIs are intentionally out of scope for this spec set.
