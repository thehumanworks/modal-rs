## ADR 0001: Sandbox API surface

### Status
Accepted — 2026-01-29

### Context
The Rust SDK needs a sandbox UX that matches Modal’s Python and JavaScript SDKs.
Our previous API exposed `ModalClient::create_sandbox` and `ModalClient::terminate_sandbox`,
but these methods are inconsistent with the namespaced service approach used in JS
and the static constructor approach used in Python.

Rust’s async + borrowing rules also make it impractical to store a borrowed client
inside a `Sandbox` while keeping the client usable elsewhere.

### Decision
Use a **namespaced client service** and **static constructors**:
- `client.sandboxes().create(...)` / `client.sandboxes().terminate(...)`
- `Sandbox::create(&mut client, ...)`, `Sandbox::from_id(...)`, `Sandbox::from_name(...)`

Remove `ModalClient::create_sandbox` and `ModalClient::terminate_sandbox` to keep the API
consistent and avoid multiple competing entrypoints.

### Consequences
- Sandbox operations always require an explicit `&mut ModalClient`.
- The `Sandbox` type remains an ID-only handle, avoiding shared-mutability or lifetime issues.
- Call sites must update to the new entrypoints.
