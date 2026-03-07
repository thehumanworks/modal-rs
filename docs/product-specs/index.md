# Product Specs Index

This directory tracks expected `modal-rs` SDK behavior and parity targets.

## Published baseline

- `modal-rs` is published on crates.io as `0.1.1`.
- Current public API surface snapshot: `modal-rs-surface.md`.

## Focus areas

- [~] App/function authoring metadata parity (schedule, retry policy, stable placement fields).
- [~] Function invocation parity (`Function.remote`, `Function.spawn`) including CBOR/Pickle behavior.
- [~] Sandbox lifecycle and exec-stream behavior.
- [~] Volume APIs (v2 helpers and large transfer behavior).
- [~] Output/log streaming controls.
- [~] Client metadata/auth-token parity with libmodal Go/JS.

## Status convention

- `[x]` complete
- `[~]` in progress
- `[ ]` planned

Add feature-specific spec files here when introducing new APIs or behavior changes.
