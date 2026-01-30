# ADR-002: SDK Abstractions

**Status:** In Progress  
**Date:** 2026-01-29

## Context

The Modal gRPC API is verbose. We want ergonomic Rust abstractions matching the Python SDK patterns.

## Decision

Create high-level wrapper types that:
1. Hide gRPC complexity behind idiomatic Rust APIs
2. Use options structs with `Default` for optional parameters
3. Provide `inner_mut()` escape hatch for raw gRPC access

### Abstractions Status

| Abstraction | Status | Description |
|-------------|--------|-------------|
| `ModalClient` | ✅ Done | TLS + auth wrapper |
| `App` | ✅ Done | App ID + name + environment |
| `AppOptions` | ✅ Done | Options for `get_or_create_app` |
| `Image` | ✅ Done | Container image reference |
| `Sandbox` | ✅ Done | Sandbox struct with ID |
| `SandboxOptions` | ✅ Done | Create options (timeout, entrypoint) |

### Pattern: Options Structs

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

## Consequences

- API mirrors Python SDK where sensible
- Users can always drop to raw gRPC via `inner_mut()`
- Options structs allow non-breaking additions
