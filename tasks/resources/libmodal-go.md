# libmodal Go SDK Map (Reference For Rust Parity)

Source: `gh://modal-labs/libmodal/modal-go`

The Go SDK is a strong parity reference because its API is explicit and maps cleanly to gRPC.

## Public Services Exposed On Client

From `gh://modal-labs/libmodal/modal-go/client.go` (client struct fields):

- `Apps`
- `CloudBucketMounts`
- `Cls`
- `Functions`
- `FunctionCalls`
- `Images`
- `Proxies`
- `Queues`
- `Sandboxes`
- `Secrets`
- `Volumes`

Rust parity should provide similar namespaced services on `ModalClient`.

## Key Modules And What They Imply For Rust

### Client / Config / Auth / Interceptors

- `client.go` — connection management, TLS, optional interceptors, input-plane clients, client close, env var overrides.
- `config.go` — config parsing and profile selection.
- `auth_token_manager.go` — background auth refresh.
- `logger.go` — log level resolution.
- `retries.go` — retry policy and retryable gRPC codes.

Rust parity should include:
- config precedence and profile selection (env vars first, then MODAL_PROFILE, then active profile)
- clean shutdown (`close`) that stops background workers and closes channels
- retry policy shared by unary and streaming calls where safe

### Sandboxes

- `sandbox.go` — full sandbox create params, validation, list, tunnels, filesystem snapshot/mount.
- `sandbox_filesystem.go` — file operations via Task Command Router.

Important parity points:
- `buildSandboxCreateRequestProto` does input validation for timeouts/workdir/networking.
- `SandboxService.List` returns an iterator-like type.
- Exec uses Task Command Router and models I/O streams with resume logic in some cases.

### Functions / Invocation / FunctionCall

- `function.go` — Function lookup, remote + spawn, autoscaler updates, stats, webhook restrictions.
- `invocation.go` — `FunctionMap` and input-plane map APIs (MapAwait, MapStartOrContinue, MapCheckInputs).
- `function_call.go` — fetch/cancel/await outputs, likely supports streaming batches.
- Uses CBOR + Python pickle for argument compatibility.

Rust parity should include:
- CBOR encoding and (where needed) pickle compatibility
- invocation abstractions similar to `Invocation` / `FunctionCall`

### Storage

- `volume.go` — fromName/ephemeral/delete + readOnly flag + closeEphemeral heartbeat cancellation.
- `queue.go` — fromName/ephemeral/delete + queue operations, partitions, TTL, typed empty/full errors.
- `cloud_bucket_mount.go` — mount config object that serializes into proto.

### Images / Secrets / Proxy / Cls

- `image.go` — registry sources, dockerfile layering/build streaming, delete.
- `secret.go` — fromName/FromMap(delete), merge env into secrets helper; required key error mapping.
- `proxy.go` — fromName lookup.
- `cls.go` — class binding, method access, runtime overrides, concurrency/batching.

### Error Mapping

- `errors.go` — typed errors (NotFound, AlreadyExists, Invalid, QueueEmpty, QueueFull, SandboxTimeout, etc.).

