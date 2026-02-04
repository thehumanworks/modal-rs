# libmodal JS SDK Map (Reference For Rust Parity)

Source: `gh://modal-labs/libmodal/modal-js`

Primary public exports live in `src/index.ts` and define the parity target for the Rust SDK.

## Public API Surface (Exports)

From `gh://modal-labs/libmodal/modal-js/src/index.ts`:

- Client
  - `ModalClient`, `initializeClient`, `close`, `ClientOptions`, `ModalClientParams`
  - Config: `Profile`
  - Logging: `Logger`, `LogLevel`
- Core objects/services
  - Apps: `App`, `AppService`
  - Images: `Image`, `ImageService`
  - Secrets: `Secret`, `SecretService`
  - Volumes: `Volume`, `VolumeService`
  - Queues: `Queue`, `QueueService`
  - Sandboxes: `Sandbox`, `SandboxService`, `ContainerProcess`, plus sandbox type params (`SandboxCreateParams`, `SandboxExecParams`, etc.)
  - Functions: `Function_`, `FunctionService`
  - Function calls: `FunctionCall`, `FunctionCallService`
  - Classes: `Cls`, `ClsService`, `ClsInstance`
  - Proxies: `Proxy`, `ProxyService`
  - Cloud buckets: `CloudBucketMount`, `CloudBucketMountService`
- Supporting runtime pieces
  - Retries: `Retries`
  - Streams: `ModalReadStream`, `ModalWriteStream`
  - Command router: `TaskCommandRouterClientImpl`
  - Files: `SandboxFile`, `SandboxFileMode`
  - Errors: `RemoteError`, `InvalidError`, `NotFoundError`, `AlreadyExistsError`, `QueueEmptyError`, `QueueFullError`, `SandboxTimeoutError`, etc.

## Key Module Notes (What Rust Must Match)

### Client / Config / Auth

- `src/client.ts` — environment resolution, retry helpers, creating control-plane and input-plane clients.
- `src/auth_token_manager.ts` — background auth token refresh.
- `src/config.ts` — profile parsing and environment name selection.
- `src/logger.ts` — log-level control and output behavior.

Rust parity should include:
- config precedence (env vars, profile selection)
- structured errors mapped from gRPC codes
- retry/backoff for transient gRPC failures (and some streaming resumes)

### Sandboxes

Primary: `src/sandbox.ts`
- Create options cover resources (cpu/mem/gpu), timeouts, idle timeout, workdir, env, secrets, volumes, cloud bucket mounts, PTY, ports, networking, regions/cloud placement, verbose/name/experimental options.
- Exec uses Task Command Router and supports stdout/stderr streaming + stdin writes.
- List is an async generator.
- Tunnels/ports and `snapshotFilesystem()` are exposed.
- File operations go through `src/sandbox_filesystem.ts` and Task Command Router RPCs (`TaskMountDirectory`, `TaskSnapshotDirectory`).

Related:
- `src/task_command_router_client.ts` — retries, JWT refresh on UNAUTHENTICATED, offset-based stream resume.
- `src/streams.ts` — wrapper streams returned from exec and logs.

### Functions + FunctionCall + Invocation

Primary:
- `src/function.ts` — `FunctionService.fromName`, `Function_.remote()`, `spawn()`, retries, and multi-format input encoding (CBOR/pickle paths).
- `src/invocation.ts` — control-plane vs input-plane invocation implementations, output awaiting.
- `src/function_call.ts` — get/cancel, output polling/awaiting.
- `src/serialization.ts`, `src/pickle.ts` — encoding formats and compatibility with Python.
- `src/retries.ts` — retry policy parsing used by functions and Cls.

### Cls (Classes)

Primary: `src/cls.ts`
- Loads a `service function` tagged `${ClsName}.*`, reads class parameter schema, binds parameters via `functionBindParams`, and exposes instance methods as `Function_`.
- Supports runtime overrides: `withOptions`, `withConcurrency`, `withBatching`.
- Supports env/secrets merge and volume mounts.

### Storage

- `src/volume.ts` — fromName/ephemeral/delete + readOnly + closeEphemeral heartbeat stop.
- `src/queue.ts` — get/put/getMany/putMany/clear/len/iterate with partitions + TTL + typed errors for empty/full.
- `src/cloud_bucket_mount.ts` — purely client-side mount config object; encoded into proto at sandbox/function creation time.

### Errors

- `src/errors.ts` — maps gRPC codes and Modal-specific messages to typed errors.

