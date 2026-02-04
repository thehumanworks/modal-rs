# Prompt For GPT-5.2 Pro: Complete modal-rs Parity In One Turn

You are GPT-5.2 Pro acting as a senior Rust SDK engineer.

Goal: bring this repository's Rust SDK (`crates/modal-rs`) to **complete parity** with Modal's Go and JS SDKs:

- Go: `gh://modal-labs/libmodal/modal-go`
- JS: `gh://modal-labs/libmodal/modal-js`

Use Modal Python SDK (`gh://modal-labs/modal-client`) and Modal docs only for semantics when Go/JS omit details.

## Inputs

You have the full repository content. Treat:

- `tasks/ROADMAP.md` as the **source of truth** for what must be implemented.
- `tasks/resources/` as the **reference index** (SDK file pointers + Modal docs pointers).

## Hard Requirements

1. Implement every remaining unchecked/in-progress item in `tasks/ROADMAP.md` until the roadmap reaches 100% parity with libmodal-go and libmodal-js.
2. Keep the Rust SDK idiomatic and service-oriented:
   - `client.apps()`, `client.images()`, `client.secrets()`, `client.volumes()`, `client.queues()`, `client.functions()`, `client.function_calls()`, `client.cls()`, `client.sandboxes()`, `client.cloud_bucket_mounts()`, `client.proxies()`, etc.
3. Preserve existing patterns:
   - Do not edit generated protobuf output.
   - Keep errors `clippy`-clean; run `cargo clippy -- -D warnings`.
   - Keep unit tests close to code; add integration tests under `tests/` when needed.
4. Update `tasks/ROADMAP.md` as you complete items (check them off).
5. Update `tasks/resources/` if you discover new reference material that materially affects parity (add a note + point to SDK/doc sources).
6. Do not commit secrets or require live Modal credentials in tests by default.

## Output Format (VERY IMPORTANT)

In a single response:

1. Provide a **zip file** of the fully updated repository (including all code changes) as the primary artifact.
2. Then provide a short, concrete summary:
   - what was implemented (by major subsystem)
   - how to run tests (`cargo test -p modal-rs`, etc.)
   - any remaining limitations (should be none for Go/JS parity)

## Suggested Implementation Workflow (You must execute this, not just describe it)

1. Enumerate libmodal-go and libmodal-js public APIs (use `tasks/resources/`).
2. For each missing item, implement in Rust with a matching abstraction and ergonomic types.
3. Add/adjust unit tests and doc-tests to keep coverage and prevent regressions.
4. Ensure `tasks/ROADMAP.md` reflects completion and that `tasks/resources/INDEX.md` stays consistent.

