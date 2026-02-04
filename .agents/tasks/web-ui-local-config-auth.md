# Feature: Auto-load Credentials from `~/.modal.toml`

## Overview

Avoid manual token entry by reading the local Modal config file and pre-filling the UI with `token_id` and `token_secret` when available. This must be gated to loopback binds for safety.

## Current Behavior

- The web UI requires manual input of token ID/secret and stores them in local storage.
- The backend exposes only `/api/auth/validate` and sandbox routes.

## Desired Behavior

- The web UI attempts to load credentials from `~/.modal.toml` on startup.
- If credentials are found, the UI auto-fills them.
- If not found, the UI continues to prompt for manual entry.
- The backend endpoint is only available when bound to loopback (e.g., `127.0.0.1` or `::1`).

## Implementation Details

1. Backend endpoint:
   - Add `GET /api/auth/local-config` in `modalrs/src/web/routes/auth.rs`.
   - Gate access via `AppState.allow_local_config`, set in `modalrs/src/web/server.rs` based on bind address.
   - On success, return JSON:
     - `token_id`, `token_secret`, `source: "modal.toml"`.
   - On missing config or missing tokens, return `204 No Content`.
   - On errors, return `500` with a generic error message (log details server-side).

2. Web server state:
   - Add `allow_local_config: bool` to `AppState` in `modalrs/src/web/state.rs`.

3. Frontend auto-load:
   - Add `api.getLocalConfig()` in `modalrs/web/src/api/client.ts`.
   - In `modalrs/web/src/App.tsx`, attempt auto-load on first render if no credentials.
   - Extend the auth store to record `source` (`manual` or `config`).
   - Show a small note in Settings when credentials were loaded from `~/.modal.toml`.

4. Tests:
   - Add tests for:
     - `403 Forbidden` when loopback gating is disabled.
     - `204 No Content` when config is missing.
     - `200 OK` when config is present.

## Success Criteria

- With loopback bind and valid config, UI auto-fills credentials.
- With missing config, UI prompts for manual entry.
- With non-loopback bind, endpoint returns 403 and UI prompts for manual entry.

## Test Plan

Automated:
- Unit tests in `modalrs/src/web/routes/auth.rs` for the new endpoint.

Manual:
- Run `modalrs web` (loopback) and verify credentials load without manual entry.
- Bind to `0.0.0.0` and verify manual entry is required.

## Quality Expectations

- Do not log secrets.
- Keep the endpoint local-only.
- Pass `cargo fmt --all`, `cargo clippy -p modalrs -- -D warnings`, `cargo test -p modalrs`, `cargo build -p modalrs --release`.
