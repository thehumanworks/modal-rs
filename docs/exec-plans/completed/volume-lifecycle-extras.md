# Volume Lifecycle Extras Parity

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this work lands, the Rust volume API will cover the remaining lifecycle methods missing from the current crate: commit, reload, and rename. A user managing long-lived volumes should be able to finish mutation cycles, refresh mounted state, and rename resources through the same `VolumeService` surface that already handles create, list, upload, download, copy, and remove.

## Progress

- [x] (2026-03-07 12:09Z) Isolated the remaining volume lifecycle gaps from the proto audit.
- [x] (2026-03-07 19:30Z) Moved this plan from `docs/exec-plans/todo/` to `docs/exec-plans/active/` and re-read the scoped proto/module/docs files before editing.
- [x] (2026-03-07 19:44Z) Added `VolumeService::commit`, `VolumeService::reload`, and `VolumeService::rename` in `crates/modal-rs/src/volume.rs`.
- [x] (2026-03-07 19:44Z) Added `VolumeCommitResult` plus offline unit coverage for request shaping, validation, and local rename-handle updates.
- [x] (2026-03-07 19:46Z) Updated crate exports and repo docs for the new volume lifecycle surface.
- [x] (2026-03-07 19:51Z) Ran `cargo fmt --all`, `cargo clippy -p modal-rs -- -D warnings`, `cargo test -p modal-rs`, and `cargo build -p modal-rs --release` successfully.
- [x] (2026-03-07 19:53Z) Moved this plan to `docs/exec-plans/completed/` after recording the final completion note.

## Surprises & Discoveries

- Observation: Volume file operations are already one of the most complete domains in the Rust crate.
  Evidence: `crates/modal-rs/src/volume.rs` already covers create, delete, list, file list, upload, download, copy, and remove.
- Observation: The remaining missing volume features are concentrated in a small set of lifecycle RPCs.
  Evidence: `crates/modal-rs/src/api.proto` includes `VolumeCommit`, `VolumeReload`, and `VolumeRename`.
- Observation: `modal-go` currently exposes only a subset of the overall proto volume surface, so the protobuf file is the more complete source of truth here.
  Evidence: audited `go/volume.go` is narrower than `api.proto`.
- Observation: The commit RPC is the only one of the three lifecycle methods that returns user-visible metadata.
  Evidence: `VolumeCommitResponse` in `crates/modal-rs/src/api.proto` contains only `skip_reload`, while `VolumeReload` and `VolumeRename` return `google.protobuf.Empty`.
- Observation: Existing offline unit tests in `crates/modal-rs/src/volume.rs` do not mock gRPC calls, so request-construction helpers are the narrowest way to verify validation and request shape locally.
  Evidence: the file's current `#[cfg(test)]` module only exercises pure helpers such as block splitting, option builders, and V2 validation.

## Decision Log

- Decision: Keep this work as a small standalone plan rather than folding it into the broader storage plan.
  Rationale: The missing features are tightly scoped, directly adjacent to the existing `VolumeService`, and can be landed independently without new modules.
  Date/Author: 2026-03-07 / Codex
- Decision: Expose `commit` as `Result<VolumeCommitResult>` and keep `reload`/`rename` as direct methods, with `rename` returning an updated `Volume` handle.
  Rationale: `VolumeCommit` is the only RPC with meaningful response metadata (`skip_reload`). Returning a cloned renamed handle keeps the existing `Volume` model useful without requiring a mutable caller-owned handle or leaking generated proto types.
  Date/Author: 2026-03-07 / Codex
- Decision: Add private request-building helpers for the new lifecycle methods and test those helpers instead of introducing a transport mock.
  Rationale: This matches the file's existing offline test strategy and keeps the change scoped to `volume.rs`.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Volume lifecycle parity for the remaining administrative methods is now complete inside `VolumeService`. The crate gained additive commit/reload/rename helpers, commit result typing, matching exports/docs, and passing offline verification across fmt, clippy, tests, and release build.

## Context and Orientation

`crates/modal-rs/src/volume.rs` already contains the full public `Volume` and `VolumeService` implementation. It uses typed option structs, helper methods, and unit tests in the same file. This plan should stay inside that file unless a tiny shared helper extraction is needed. The relevant protobuf request types are `VolumeCommitRequest`, `VolumeReloadRequest`, and `VolumeRenameRequest` in `crates/modal-rs/src/api.proto`.

In this context, “commit” means persisting staged changes in the volume, “reload” means refreshing mounted state in running containers, and “rename” means changing the deployment name for a volume object.

## Plan of Work

Add additive `VolumeService` methods for commit, reload, and rename. Reuse the existing validation style for empty identifiers and inconsistent option combinations. Since `VolumeCommit` returns `skip_reload`, expose that through a narrow `VolumeCommitResult` and keep `reload`/`rename` as direct methods. Implement local helper functions for request building so offline unit tests can verify the new surface without network dependencies.

After the methods land, add unit tests for request construction and any validation logic, then update `docs/product-specs/modal-rs-surface.md` if the surface gains new public types beyond the methods themselves.

## Concrete Steps

Run from repository root `/Users/mish/.codex/worktrees/466b/modal-rs`.

    rg -n 'VolumeCommit|VolumeReload|VolumeRename' crates/modal-rs/src/api.proto
    sed -n '515,1120p' crates/modal-rs/src/volume.rs

After implementation:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release

Implementation status as of 2026-03-07 19:46Z:

    `VolumeService` now exposes `commit(&Volume) -> Result<VolumeCommitResult>`,
    `reload(&Volume) -> Result<()>`, and `rename(&Volume, &str) -> Result<Volume>`.
    `VolumeCommitResult` currently contains `skip_reload: bool`.

## Validation and Acceptance

Acceptance is met when a Rust user can call typed `VolumeService` methods to commit, reload, and rename a volume, when the commit result exposes `skip_reload` without leaking generated proto types, and when the methods are covered by offline unit tests and pass the standard crate quality gates.

## Idempotence and Recovery

This is additive work in one existing file. If a method signature changes during implementation, update all related tests and exports in the same change. If a live verification step is added and cannot run without credentials, keep it ignored and rely on offline tests for mandatory validation.

## Artifacts and Notes

    Remaining volume RPCs in scope:
    - VolumeCommit
    - VolumeReload
    - VolumeRename

    Added local test coverage for:
    - `VolumeCommitResult` proto mapping
    - commit/reload/rename request construction
    - rename input validation
    - renamed-handle name updates without mutating the original handle

    Verification transcripts:
    - `cargo fmt --all` -> exited 0
    - `cargo clippy -p modal-rs -- -D warnings` -> exited 0
    - `cargo test -p modal-rs` -> `151 passed; 0 failed` and `6 doc tests passed`
    - `cargo build -p modal-rs --release` -> exited 0

## Interfaces and Dependencies

Expected files and surfaces:

- `crates/modal-rs/src/volume.rs`
- `crates/modal-rs/src/lib.rs`
- `docs/product-specs/modal-rs-surface.md`

The public API should remain an additive extension of `VolumeService` and should not require new top-level namespaces.

Change note (2026-03-07, Codex): Updated the plan after implementation and verification, recording the shipped `VolumeCommitResult`/rename-handle API shape, the helper-based offline test strategy, the successful cargo gate results, and the exact worktree root used for reruns before moving the plan to `completed`.
