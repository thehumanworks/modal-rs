# Client / Config / Auth / Retry Parity Notes (Go + JS + Python semantics)

This file captures the key `ModalClient` behaviors from libmodal-go and libmodal-js
that Rust should match.

## Primary References

- JS:
  - `gh://modal-labs/libmodal/modal-js/src/index.ts` (public exports)
  - `gh://modal-labs/libmodal/modal-js/src/client.ts` (client, middleware, retries, default client)
  - `gh://modal-labs/libmodal/modal-js/src/config.ts` (profile resolution)
  - `gh://modal-labs/libmodal/modal-js/src/auth_token_manager.ts` (auth token refresh)
  - `gh://modal-labs/libmodal/modal-js/src/logger.ts` (log levels)
  - `gh://modal-labs/libmodal/modal-js/src/validation.ts` (param rename guard, JS-only)
  - `gh://modal-labs/libmodal/modal-js/src/version.ts` (SDK version)
- Go:
  - `gh://modal-labs/libmodal/modal-go/client.go` (client init/close, cp/ip clients)
  - `gh://modal-labs/libmodal/modal-go/config.go` (profile resolution)
  - `gh://modal-labs/libmodal/modal-go/auth_token_manager.go` (auth token refresh)
  - `gh://modal-labs/libmodal/modal-go/logger.go` (log levels)
- Python semantics (non-parity, but used by Go/JS and useful for Rust):
  - `gh://modal-labs/modal-client/modal/_utils/grpc_utils.py` (HTTP2 window sizes, retry helpers)

## Config / Profile Resolution

### Config file

- Default config path: `~/.modal.toml`
- Override path: `MODAL_CONFIG_PATH`
- Profile selection:
  - Env var: `MODAL_PROFILE`
  - Otherwise select the first profile with `active = true`

### Fields (JS and Go)

Common fields:
- `server_url`
- `token_id`
- `token_secret`
- `environment`
- `image_builder_version` (Go) / `imageBuilderVersion` (JS)
- `loglevel`

JS-only field:
- `task_command_router_insecure` (also env var `MODAL_TASK_COMMAND_ROUTER_INSECURE`)

### Env var precedence

Both Go and JS treat env vars as overriding file values:
- `MODAL_SERVER_URL`
- `MODAL_TOKEN_ID`
- `MODAL_TOKEN_SECRET`
- `MODAL_ENVIRONMENT`
- `MODAL_IMAGE_BUILDER_VERSION`
- `MODAL_LOGLEVEL`

## Client Initialization Options (Parity Targets)

### JS: `ModalClientParams`

From `modal-js/src/client.ts`:
- `tokenId`, `tokenSecret`, `environment`
- `endpoint` (server URL override)
- `timeoutMs` (per-call timeout middleware)
- `maxRetries` (retry middleware default)
- `logger` and/or `logLevel`
- `grpcMiddleware[]` (custom gRPC middleware appended after built-ins)
- `cpClient` (custom control-plane gRPC client for tests)

### Go: `ClientParams`

From `modal-go/client.go`:
- `TokenID`, `TokenSecret`, `Environment`
- `Config` (override parsed config struct)
- `Logger`
- `ControlPlaneClient` + `ControlPlaneConn` (for tests / cleanup)
- `GRPCUnaryInterceptors[]` / `GRPCStreamInterceptors[]` appended after built-ins

## Request Metadata / Headers (Highly Important)

JS auth middleware sets:
- `x-modal-client-type` (libmodal-js constant)
- `x-modal-client-version` (set to `"1.0.0"` to mimic a Python client version)
- `x-modal-libmodal-version` (e.g. `modal-js/<package-version>`)
- `x-modal-token-id`
- `x-modal-token-secret`
- `x-modal-auth-token` (a short-lived token fetched via `AuthTokenGet`, see below)

These headers are sent on all requests.

## Auth Token Manager (Short-lived `x-modal-auth-token`)

Both Go and JS:
- call `AuthTokenGet` to fetch a token
- decode the JWT `exp` claim to compute expiry
- refresh the token `REFRESH_WINDOW = 5 minutes` before expiry
- allow on-demand refresh if a call needs a token and current token is expired
- stop the background refresh loop on `client.close()`

Rust parity implication:
- implement an `AuthTokenManager` equivalent and inject `x-modal-auth-token`
- avoid using auth token when calling `AuthTokenGet` itself (deadlock prevention)

## Retries + Idempotency Key (Unary Calls)

JS implements unary retries via a middleware:
- retries are disabled for streaming calls
- retryable status codes: `DEADLINE_EXCEEDED`, `UNAVAILABLE`, `CANCELLED`, `INTERNAL`, `UNKNOWN`
- uses one idempotency key per logical call (across all attempts)
- injects retry metadata:
  - `x-idempotency-key`
  - `x-retry-attempt`
  - `x-retry-delay`

Rust parity implication:
- centralize retry policy and make it reusable by services
- ensure idempotency key semantics match (one per call)

## gRPC Transport Knobs

JS sets channel options (node gRPC) to allow large payloads.
Python configures HTTP/2 window sizes to 64MiB:
- `http2_connection_window_size = 64 * 1024 * 1024`
- `http2_stream_window_size = 64 * 1024 * 1024`

Rust parity implication:
- consider setting tonic/h2 transport settings similarly (especially recv/send limits),
  or document defaults/limitations.

