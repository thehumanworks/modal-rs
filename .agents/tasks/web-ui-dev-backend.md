# Feature: Start Backend with `bun run dev`

## Overview

The Vite dev server proxies `/api` to `http://localhost:8080`, but the backend web server is not started by default. This causes `ECONNREFUSED` when the UI queries `/api/sandboxes`.

## Current Behavior

- `modalrs/web/vite.config.ts` proxies `/api` to `http://localhost:8080`.
- `modalrs/web/package.json` `dev` script runs only `vite`.
- Running `bun run dev` yields `/api` proxy errors unless the backend is started manually.

## Desired Behavior

- `bun run dev` starts both Vite and the `modalrs web` backend.
- Proxy errors are eliminated in the common dev workflow.

## Implementation Details

1. Update `modalrs/web/package.json`:
   - Change `dev` to run both backend and frontend concurrently.
   - Use `concurrently` to run:
     - `cargo run --manifest-path ../Cargo.toml -p modalrs -- web`
     - `vite`
   - Add `concurrently` to `devDependencies`.

## Success Criteria

- `bun run dev` starts both backend and frontend.
- `GET /api/sandboxes` via the UI no longer produces `ECONNREFUSED`.

## Test Plan

Manual:
- Run `bun run dev` in `modalrs/web`.
- Confirm both processes start and Vite proxy works.
- Add credentials in the UI and verify sandboxes load without errors.

## Quality Expectations

- Keep scripts cross-platform where possible.
- No changes to production build output.
