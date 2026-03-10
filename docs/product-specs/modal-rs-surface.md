# modal-rs Public Surface Snapshot

This snapshot reflects the exported SDK surface from `crates/modal-rs/src/lib.rs` in the current
working tree.

This is a curated surface map, not a mechanically generated symbol dump. When exact re-export
coverage matters, `crates/modal-rs/src/lib.rs` is authoritative.

## Service domains

- Agent images: `AgentImageBuilder`, `AgentImageKind`, `BaseImageOptions`
- Authoring metadata: `Schedule`, `Cron`, `Period`, `Retries`, `SchedulerPlacement`
- Auth: `AuthService`, token-flow helpers (`TokenFlow`, `TokenFlowCreateOptions`, `TokenInfo`, `ModalCredentials`)
- Apps: `App`, `AppService`, create/deploy/publish helpers (`AppCreate*`, `AppDeploy*`, `AppPublish*`), history/layout/object/tag helpers (`AppCommitInfo`, `AppGetObjectsOptions`, `AppSetObjectsOptions`, `AppObject*`), log streaming (`AppLogs*` types)
- Classes: `Cls`, `ClsService`, instance binding (`ClsInstance`, `ClsFromNameOptions`, `ClsParameterValue`)
- Clusters: `ClusterService`, `ClusterInfo`
- Config: low-level profile/config helpers in the public `config` module (`ModalConfig`, `ModalProfile`, `read_modal_config`, profile activation and selection helpers)
- Containers/tasks: `ContainerService`, `ContainerInfo`, exec/session helpers (`ContainerExecOptions`, `ContainerExecSession`, `ContainerExecOutputStream`)
- Domains: `DomainService`, `DomainInfo`, `DomainCreateResult`, DNS/certificate status helpers
- Functions: `Function`, `FunctionService`, invocation (`FunctionCall`, `FunctionMapOutput`), authoring (`FunctionPrecreateSpec`, `FunctionCreateSpec`, `ClassCreateSpec`, typed create/precreate results), prepared deployment (`PreparedFunctionDeploymentSpec`, `PreparedFunctionDeploymentResult`, `PreparedFunctionRelease*`), control-plane helpers (`FunctionCurrentStats`, `FunctionSchedulingParams`, `FunctionCallGraph*`)
- Containers/tasks: `ContainerService`, `ContainerInfo`, typed exec session (`ContainerExecSession`) with output/input/wait wrappers (`ContainerExecOutput*`, `ContainerExecInput`)
- Clusters: `ClusterService`, `ClusterInfo`, `ClusterNodeInfo`
- Images: `Image`, `ImageService`, `ImageDockerfileCommandsOptions`, `ImageFromRegistryOptions`, `ImageRegistryAuth`, Debian slim and authenticated registry constructors, pip/local-copy image helpers
- Mounts: `Mount`, `MountService`, `MountUploadFile`
- Network file systems: `NetworkFileSystem`, `NetworkFileSystemService`, file/listing helpers
- Sandboxes: `Sandbox`, `SandboxSnapshot`, `SandboxService`, exec/log/tunnel APIs, connect-token helpers, tag/resource-usage helpers, snapshot/restore helpers, directory/image snapshot helpers
- Sandbox filesystem: `SandboxFilesystem`, `SandboxFile`, whole-file read/write and local-copy helpers
- Tunnels: `TunnelService`, `TunnelStartOptions`, `TunnelEndpoint`
- Volumes: `Volume`, `VolumeService`, lifecycle/upload/download/copy/list APIs, `VolumeCommitResult`
- Secrets: `Secret`, `SecretService`
- Dicts: `Dict`, `DictService`
- Queues: `Queue`, `QueueService`, typed create/from-name/delete/list helpers plus put/get/clear/len/iterate operations
- Proxies: `Proxy`, `ProxyService`, typed lookup/list helpers and proxy-IP status metadata
- Environments: `EnvironmentService`, `EnvironmentInfo`, `EnvironmentMetadataInfo`, `EnvironmentUpdateOptions`
- Workspaces: `WorkspaceService`, `WorkspaceLookupInfo`, `WorkspaceBillingReportOptions`, `WorkspaceBillingReportEntry`
- Cloud bucket mounts: `CloudBucketMount`, `CloudBucketMountMetadataTtl`

## Cross-cutting SDK APIs

- Client/session: `ModalClient`, `AppOptions`, `FileDescriptor`
- App enums: `AppDeployVisibility`, `AppState`, `AppStopSource`
- Low-level enums/types: `SeekWhence`, `SystemErrorCode`, `VolumeFsVersion`
- Output gate and types: `enable_output`, `enable_output_with`, `output_enabled`, `OutputOptions`, `OutputLogEntry`
- Error model: `Error`, `Result`
- Authoring metadata values:
  - `Schedule` as the stable enum wrapper for scheduled execution
  - `Retries` with `Duration`-based delay fields
  - `SchedulerPlacement` limited to stable placement fields
- Serialization helpers:
  - CBOR in `cbor`
  - Pickle in `pickle` (including protocol-specific behavior for Dict/function payloads)

## Behavior notes with explicit parity constraints

- The public `agent_images` module now includes `get_agent_image_id(client, environment, kind)` as the non-building cached lookup path for CLI/runtime code that must reuse the latest stored agent image ID without triggering an implicit rebuild.
- App lifecycle management now includes environment-scoped listing, deploy/publish flows, deployment history, tag/object reads and writes, stop, and rollback helpers.
- `AppService::get_objects` defaults `only_class_function = true` to match newer Modal clients that avoid placeholder method functions.
- Authoring metadata now includes typed wrappers for proto-backed schedule, retry, and scheduler-placement configuration without exposing generated protobufs.
- `Cron` keeps timezone optional in Rust even though Python defaults to `UTC`; callers that want Python-equivalent behavior should set the timezone explicitly.
- `Retries` uses `std::time::Duration` publicly and currently validates the same product-facing bounds as the Python client (`backoff_coefficient` `1.0..=10.0`, `initial_delay` up to `60s`, `max_delay` `1s..=60s`) while requiring whole-millisecond precision because `FunctionRetryPolicy` stores integer millisecond fields.
- `SchedulerPlacement` intentionally excludes deprecated proto fields (`zone`, `lifecycle`, `instance_types`) even though Python still exposes them under an experimental helper.
- Auth management now includes `AuthTokenGet`, token-flow create/wait helpers, and token introspection through typed `AuthService` APIs.
- Deployed classes can now be resolved through `ClassGet`; `Cls::instance` / `Cls::instance_with_parameters` bind methods as `Function` handles through the class service function.
- Class parameter binding currently supports the proto-backed schema path (`PARAM_SERIALIZATION_FORMAT_PROTO`) with string/int/bool/bytes values.
- Domain management now includes create/list/certificate verification helpers with typed DNS/certificate mapping.
- Environment management now includes create, get-or-create, update, list, and delete helpers.
- Function calls prefer CBOR when supported by metadata and fall back to Pickle.
- Function authoring now includes typed wrappers for `FunctionPrecreate`, `FunctionCreate`, and `ClassCreate` via `FunctionService` without exposing raw protobuf request structs.
- Prepared remote-function deployment now includes `FunctionService::deploy_prepared(...)`, which composes app lookup/creation, function precreate/create, publish or deploy release, and post-release lookup into one typed workflow for artifacts that already provide `image_id` and `function_serialized`.
- `PreparedFunctionReleaseMode::Publish` maps the created function into `AppPublish.function_ids` and `definition_ids`, while `PreparedFunctionReleaseMode::Deploy` indexes the function through `AppSetObjects` before `AppDeploy`.
- Function invocation now includes high-level map APIs:
  - `Function::map` and `Function::starmap` return ordered typed results.
  - `Function::spawn_map` and `Function::spawn_starmap` return async `FunctionCall` handles.
  - `FunctionCall` exposes `poll_next`, `next_output`, `get_all_unordered`, and `get_all_ordered` for multi-input output retrieval.
- Function control now includes current stats, scheduling/autoscaler overrides, and server-side function-call graph lookup.
- Container/task support now wraps `TaskList`, `ContainerExec`, `ContainerExecGetOutput`, `ContainerExecPutInput`, `ContainerExecWait`, and `ContainerStop` through typed `ContainerService` APIs. Task-targeting accepts both `ta-...` task IDs and `sb-...` sandbox IDs (resolved to task IDs internally).
- Cluster support now wraps read-only `ClusterList` and `ClusterGet` through typed `ClusterService` APIs.
- Image registry support now includes typed constructors for static credentials, AWS ECR, and GCP Artifact Registry via `ImageRegistryConfig`, plus `Image::from_registry_with_options`/`ImageFromRegistryOptions` for additive registry auth + Python bootstrap settings.
- Image authoring now includes `Image::debian_slim()`, `Image::add_python(...)`, `Image::pip_install(...)`, `Image::pip_install_from_requirements(...)`, `Image::add_local_file(...)`, and `Image::add_local_dir(...)` with explicit copy/build-context semantics (`ImageContextFile`), not deferred mount layers.
- Large function payloads move through blob upload (`BlobCreate`) when inline limits are exceeded.
- Mount file upload and network-file-system file read/write use blob transfer once payloads exceed 4 MiB, matching Modal's large-file split between gRPC and blob storage.
- Volume lifecycle management now includes commit, reload, and rename helpers on `VolumeService`; commit returns typed `VolumeCommitResult { skip_reload }`, while rename returns an updated `Volume` handle.
- `SharedVolume*` remains the protobuf name, but the public Rust object is `NetworkFileSystem` to match current Modal product naming.
- Dict key encoding uses Pickle protocol 4 for Python compatibility.
- Queue values use pickle serialization for parity with current Modal queue clients; partition keys remain UTF-8 strings limited to 1-64 bytes, and queue partition TTL defaults to 24 hours unless overridden.
- Queue support includes named queues plus ephemeral queues with heartbeat-backed lifecycle management and explicit `close_ephemeral`.
- Proxy support intentionally stops at lookup/list even though the proto exposes create/delete/IP administration RPCs; current upstream Go and Python SDKs likewise keep proxy provisioning out of code paths.
- Sandbox exec streams through Task Command Router (`TaskExecStart`/`TaskExecStdioRead`/`TaskExecWait`).
- Sandbox lifecycle now includes typed connect-token creation, tag get/set, resource-usage lookup, checkpoint snapshot create/get/poll/wait/restore, filesystem image snapshots, and task-router-backed directory mount/snapshot helpers. Checkpoint snapshot/restore requires `SandboxOptions::with_enable_snapshot(true)` at sandbox creation; filesystem image snapshots do not.
- `SandboxSshOptions` now exposes a neutral env-forwarding builder `with_accept_env_keys(...)` for SSH `AcceptEnv` handling; `with_secret_keys(...)` remains available as a compatibility alias.
- `SandboxInfo` now preserves control-plane tags, regions, and requested resource metadata instead of dropping them during list mapping.
- `SandboxFilesystem` now includes `read_file`, `write_file`, `copy_file_to_local`, and `copy_local_file` helpers for CLI-friendly full-file transfers while `ls` remains path-only (no typed metadata in the RPC output).
- Explicit `TunnelStart`/`TunnelStop` live under a dedicated `TunnelService` because the proto RPCs are global and do not accept a sandbox ID; sandbox-scoped tunnel listing and SSH helpers remain in `SandboxService`.
- Workspace utilities now include workspace name lookup plus collected billing-report streaming.
- Container/task utilities now include typed `TaskList` wrappers plus `ContainerExec` session helpers (`wait`, output streaming, stdin write) and typed `ContainerStop`.
- `ContainerService::resolve_task_id` accepts either `ta-...` task IDs or `sb-...` sandbox IDs and resolves sandbox targets through `SandboxGetTaskId`.
- Cluster utilities now include typed `ClusterList` and `ClusterGet` wrappers with read-only `ClusterInfo` mapping.

## Out of scope

- A Rust equivalent of Python's decorator-based app authoring (`App.function`, ASGI/WSGI/FastAPI/web endpoint helpers, batching decorators) remains out of scope until the crate has a coherent function-definition and packaging story.
- Automatic packaging of local Rust functions into prepared Modal artifacts remains out of scope; `deploy_prepared(...)` starts from already prepared `FunctionDefinition` payloads.
- Raw `MapAwait` / `MapCheckInputs` / `MapStartOrContinue` orchestration RPCs remain unwrapped as direct public APIs; users should use the high-level `map`/`starmap`/`spawn_map` wrappers instead.
- Proxy create/delete/IP attach-remove RPCs remain intentionally unwrapped pending product-policy alignment with the public Modal SDKs.
- Cluster lifecycle mutation remains out of scope in this SDK pass because the current proto contract exposes read-only cluster RPCs (`ClusterList`, `ClusterGet`) but not create/stop/delete operations.
- `crates/agi` behavior and CLI APIs are intentionally out of scope for this spec set.
