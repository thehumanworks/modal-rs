# modal-rs Public Surface Snapshot

This snapshot reflects the exported SDK surface from `crates/modal-rs/src/lib.rs` in the current
working tree.

## Service domains

- Auth: `AuthService`, token-flow helpers (`TokenFlow`, `TokenFlowCreateOptions`, `TokenInfo`, `ModalCredentials`)
- Apps: `App`, `AppService`, lifecycle management (`AppInfo`, deploy/publish/history/layout/object/tag helpers), log streaming (`AppLogs*` types)
- Classes: `Cls`, `ClsService`, instance binding (`ClsInstance`, `ClsFromNameOptions`, `ClsParameterValue`)
- Domains: `DomainService`, `DomainInfo`, `DomainCreateResult`, DNS/certificate status helpers
- Functions: `Function`, `FunctionService`, invocation (`FunctionCall`), control-plane helpers (`FunctionCurrentStats`, `FunctionSchedulingParams`, `FunctionCallGraph*`)
- Images: `Image`, `ImageService`, Dockerfile command options, authenticated registry constructors
- Mounts: `Mount`, `MountService`, `MountUploadFile`
- Network file systems: `NetworkFileSystem`, `NetworkFileSystemService`, file/listing helpers
- Sandboxes: `Sandbox`, `SandboxService`, exec/log/tunnel APIs
- Tunnels: `TunnelService`, `TunnelStartOptions`, `TunnelEndpoint`
- Volumes: `Volume`, `VolumeService`, upload/download/copy/list APIs
- Secrets: `Secret`, `SecretService`
- Dicts: `Dict`, `DictService`
- Queues: `Queue`, `QueueService`, typed create/from-name/delete/list helpers plus put/get/clear/len/iterate operations
- Proxies: `Proxy`, `ProxyService`, typed lookup/list helpers and proxy-IP status metadata
- Environments: `EnvironmentService`, `EnvironmentInfo`, `EnvironmentMetadataInfo`, `EnvironmentUpdateOptions`
- Workspaces: `WorkspaceService`, `WorkspaceLookupInfo`, `WorkspaceBillingReportOptions`, `WorkspaceBillingReportEntry`
- Cloud bucket mounts: `CloudBucketMount`, `CloudBucketMountMetadataTtl`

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
- Auth management now includes `AuthTokenGet`, token-flow create/wait helpers, and token introspection through typed `AuthService` APIs.
- Deployed classes can now be resolved through `ClassGet`; `Cls::instance` / `Cls::instance_with_parameters` bind methods as `Function` handles through the class service function.
- Class parameter binding currently supports the proto-backed schema path (`PARAM_SERIALIZATION_FORMAT_PROTO`) with string/int/bool/bytes values.
- Domain management now includes create/list/certificate verification helpers with typed DNS/certificate mapping.
- Environment management now includes create, get-or-create, update, list, and delete helpers.
- Function calls prefer CBOR when supported by metadata and fall back to Pickle.
- Function control now includes current stats, scheduling/autoscaler overrides, and server-side function-call graph lookup.
- Image registry support now includes typed constructors for static credentials, AWS ECR, and GCP Artifact Registry via `ImageRegistryConfig`.
- Large function payloads move through blob upload (`BlobCreate`) when inline limits are exceeded.
- Mount file upload and network-file-system file read/write use blob transfer once payloads exceed 4 MiB, matching Modal's large-file split between gRPC and blob storage.
- `SharedVolume*` remains the protobuf name, but the public Rust object is `NetworkFileSystem` to match current Modal product naming.
- Dict key encoding uses Pickle protocol 4 for Python compatibility.
- Queue values use pickle serialization for parity with current Modal queue clients; partition keys remain UTF-8 strings limited to 1-64 bytes, and queue partition TTL defaults to 24 hours unless overridden.
- Queue support includes named queues plus ephemeral queues with heartbeat-backed lifecycle management and explicit `close_ephemeral`.
- Proxy support intentionally stops at lookup/list even though the proto exposes create/delete/IP administration RPCs; current upstream Go and Python SDKs likewise keep proxy provisioning out of code paths.
- Sandbox exec streams through Task Command Router (`TaskExecStart`/`TaskExecStdioRead`/`TaskExecWait`).
- Explicit `TunnelStart`/`TunnelStop` live under a dedicated `TunnelService` because the proto RPCs are global and do not accept a sandbox ID; sandbox-scoped tunnel listing and SSH helpers remain in `SandboxService`.
- Workspace utilities now include workspace name lookup plus collected billing-report streaming.

## Out of scope

- Raw `MapAwait` / `MapCheckInputs` / `MapStartOrContinue` orchestration RPCs remain unwrapped until the SDK grows a higher-level async-map surface.
- Proxy create/delete/IP attach-remove RPCs remain intentionally unwrapped pending product-policy alignment with the public Modal SDKs.
- `crates/agi` behavior and CLI APIs are intentionally out of scope for this spec set.
