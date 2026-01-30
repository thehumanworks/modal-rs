# Handoff — Modal Rust SDK Parity Work (as of 2026-01-29)

This handoff is written so a fresh agent can resume work with no prior context. Read this file, then open `tasks/ROADMAP.md` for the current parity checklist.

## Objective
Continue building the Rust SDK (`crates/modal-rs`) toward parity with Modal’s Go/JS/Python SDKs, prioritizing high‑value components. The roadmap of remaining work lives in `tasks/ROADMAP.md` and is the source of truth for what’s left to map.

## Current State (already implemented)
### Image layering/build
- File: `crates/modal-rs/src/image.rs`
- Implemented:
  - `Image::from_registry(tag)` (public registry only; no auth yet)
  - `Image::from_id(id)` (ID reference)
  - `Image::dockerfile_commands(commands, options)` returns a new layered Image
  - `Image::build(&mut self, &mut ModalClient, &App)` builds layers with `ImageGetOrCreate` and waits via `ImageJoinStreaming`
  - GPU parsing (`"A100"` or `"T4:2"`)
  - Force build if `options.force_build` or `MODAL_FORCE_BUILD=1|true|yes|on`
- Errors:
  - Uses `Error::Invalid` for unsupported Dockerfile commands (COPY local context)
  - Uses `Error::Remote` for build failures/timeouts/terminated
- Unit tests in `image.rs` cover Dockerfile validation and GPU parsing.

### Secrets
- File: `crates/modal-rs/src/secret.rs`
- Implemented:
  - `SecretService::from_name(name, environment, options)`
  - `SecretService::from_map(env_map, environment, options)` (ephemeral)
  - `SecretService::delete(name, environment, options)` with allow_missing behavior
  - `merge_env_into_secrets(client, environment, env, secrets)` helper
- `Secret` is an ID handle with optional name.

### Sandboxes
- File: `crates/modal-rs/src/sandbox.rs`
- Implemented:
  - `SandboxOptions` now includes `env: HashMap<String,String>` and `secrets: Vec<Secret>`
  - Creation merges env → ephemeral secret and sends `secret_ids` into Sandbox proto

### Apps
- File: `crates/modal-rs/src/app.rs`
- Implemented:
  - `AppService` with `from_name(name, environment, AppOptions)` and `create(environment, AppCreateOptions)`
  - `AppCreateOptions { description, tags, app_state }` default `AppState::Unspecified`
  - `AppCreateResult { app, app_page_url, app_logs_url }`
  - `App` struct unchanged: `id`, `name`, `environment`

### Client + exports
- File: `crates/modal-rs/src/client.rs`
  - Added `apps() / app()`, `images() / image()`, `secrets() / secret()` accessors
  - `image_builder_version()` reads `MODAL_IMAGE_BUILDER_VERSION` or defaults to `"2024.10"`
- File: `crates/modal-rs/src/lib.rs` re-exports new types

### Errors
- File: `crates/modal-rs/src/error.rs`
  - Added `Error::Invalid(String)` and `Error::Remote(String)`

### Roadmap
- File: `tasks/ROADMAP.md` contains P0/P1/P2 parity list, with DoD and file mapping.
- Root `AGENTS.md` includes note to keep roadmap updated.

## Tests
Last run:
- `cargo test -p modal-rs` (passing)

## Known gaps / next work (see roadmap for full list)
P0 highlights:
- Sandbox exec + streaming
- Sandbox resource options (CPU/mem/GPU/ports/pty/network/etc.)
- Image registry auth helpers + delete
- Secrets list + better missing-key error mapping

## Notes / Implementation patterns
- gRPC types are in `crate::api` (generated via `tonic::include_proto!`).
- Use service pattern `client.images()/client.secrets()/client.apps()` for parity with Go/JS.
- For any new feature, update `tasks/ROADMAP.md` as it’s completed.
- The repo is in `/Users/mish/workspaces/sandbox/modal-rs`, with SDK crate at `crates/modal-rs/`.

## Where to start next
Open `tasks/ROADMAP.md` and pick the first P0 item. If you need a concrete next item:
- Implement sandbox exec + streaming in `crates/modal-rs/src/sandbox.rs` using task_command_router.proto.
