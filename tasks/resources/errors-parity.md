# Errors Parity Notes (Go + JS)

This file captures the typed error surface and key mapping rules used by
libmodal-go and libmodal-js.

## Primary References

- JS:
  - `gh://modal-labs/libmodal/modal-js/src/errors.ts`
  - `gh://modal-labs/libmodal/modal-js/src/secret.ts` (missing key mapping)
  - `gh://modal-labs/libmodal/modal-js/src/image.ts` (image not found mapping)
  - `gh://modal-labs/libmodal/modal-js/src/queue.ts` (QueueEmpty/QueueFull semantics)
- Go:
  - `gh://modal-labs/libmodal/modal-go/errors.go`
  - `gh://modal-labs/libmodal/modal-go/secret.go` (missing key mapping)
  - `gh://modal-labs/libmodal/modal-go/image.go` (image not found mapping)
  - `gh://modal-labs/libmodal/modal-go/queue.go` (QueueEmpty/QueueFull semantics)

## Typed Errors (Public API)

### Shared (Go + JS)

- `FunctionTimeoutError`: function execution exceeded time limit.
- `RemoteError`: server-side error or Python exception.
- `InternalFailure`: retryable internal server error.
- `NotFoundError`
- `AlreadyExistsError`
- `InvalidError`
- `QueueEmptyError`: client-side timeout waiting for data.
- `QueueFullError`: client-side timeout waiting for space.
- `SandboxTimeoutError`: sandbox operation timed out.
- `SandboxFilesystemError`: invalid sandbox filesystem operation.

### Go-only (as of current libmodal-go)

- `ExecutionError`: unexpected runtime failure (distinct from `RemoteError`).

Rust parity implication:
- Rust should expose a typed error taxonomy comparable to the above, not just a single stringy error.

## Mapping Rules (Where These Come From)

### Common gRPC status code mappings

Go/JS map some gRPC statuses directly:
- `NOT_FOUND` -> `NotFoundError`
- `ALREADY_EXISTS` -> `AlreadyExistsError`
- `INVALID_ARGUMENT` (and some `FAILED_PRECONDITION`) -> `InvalidError`

### Message-pattern mappings (important)

Go/JS also map based on server message strings in some cases:

- **Secrets required-keys**
  - JS `SecretService.fromName`: when gRPC status is `FAILED_PRECONDITION` and message contains
    `"Secret is missing key"`, it throws `NotFoundError` (treated as missing resource key).

- **Image fromId/delete not found**
  - JS maps:
    - `NOT_FOUND`, OR
    - `FAILED_PRECONDITION` with `"Could not find image with ID"`
    -> `NotFoundError`

Rust parity implication:
- Rust should implement the same message-based fallbacks for parity, and unit test them.

## Client-Side Timeout Errors (Queues, Sandboxes)

Some typed errors are thrown client-side (not direct gRPC status mappings):

- `QueueEmptyError` is raised when a `queueGet` polling loop exceeds the caller's timeout.
- `QueueFullError` is raised when repeated `queuePut` calls hit `RESOURCE_EXHAUSTED` until the caller's timeout.
- `SandboxTimeoutError` is raised when sandbox wait/log/tunnel operations exceed timeouts.

Rust parity implication:
- Rust should implement these timeouts explicitly and return typed errors, rather than leaking raw gRPC timeouts.

