# Feature: Embed Web UI Assets for `modalrs web`

## Overview

Ship the web UI with the installed `modalrs` CLI by embedding `web/dist` into the binary. When the CLI is installed (outside the repo), the current static file server cannot find `web/dist`, so the UI does not load.

## Current Behavior

- `modalrs web` serves static assets from `web/dist` on disk via `ServeDir`.
- When the CLI is installed outside the repo, `web/dist` is missing, so the UI 404s.

Relevant files:
- `modalrs/src/web/routes/mod.rs`
- `modalrs/src/web/server.rs`

## Desired Behavior

- `modalrs web` serves embedded assets from `web/dist` when `--frontend-dir` is not provided.
- `--frontend-dir` continues to override embedded assets for local development.
- SPA routes (unknown paths) fall back to `index.html`.

## Implementation Details

1. Add embed dependency:
   - Use `include_dir` in `modalrs/Cargo.toml` to bundle `web/dist`.
2. Update static file routing:
   - In `modalrs/src/web/routes/mod.rs`, add an embedded asset handler that:
     - Maps `/` to `index.html`.
     - Serves `assets/*` files with correct `Content-Type` (via `mime_guess`).
     - Falls back to `index.html` if the path is not found (SPA fallback).
   - When `--frontend-dir` is set, keep serving from disk via `ServeDir`.
3. Update server wiring:
   - Ensure `modalrs/src/web/server.rs` still uses `fallback_service` with the new static handler.
4. Add tests:
   - Unit tests for embedded root (`/`) and SPA fallback (`/nonexistent/route`).

## Success Criteria

- Running `modalrs web` from an installed CLI (no local repo) loads the UI.
- `GET /` returns `200` with `text/html` content.
- `GET /nonexistent/route` returns `200` with `text/html` content.
- `--frontend-dir` continues to serve from disk (no behavior regression).

## Test Plan

Automated:
- New unit tests in `modalrs/src/web/routes/mod.rs`:
  - `embedded_index_serves_html`
  - `embedded_fallback_serves_index`

Manual:
- Install/build the CLI and run `modalrs web`; confirm the UI loads without repo assets.

## Quality Expectations

- No secrets added or logged.
- Pass `cargo fmt --all`, `cargo clippy -p modalrs -- -D warnings`, `cargo test -p modalrs`, `cargo build -p modalrs --release`.
