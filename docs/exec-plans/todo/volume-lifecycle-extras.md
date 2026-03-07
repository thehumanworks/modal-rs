# Volume Lifecycle Extras Parity

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this work lands, the Rust volume API will cover the remaining lifecycle methods missing from the current crate: commit, reload, and rename. A user managing long-lived volumes should be able to finish mutation cycles, refresh mounted state, and rename resources through the same `VolumeService` surface that already handles create, list, upload, download, copy, and remove.

## Progress

- [x] (2026-03-07 12:09Z) Isolated the remaining volume lifecycle gaps from the proto audit.
- [ ] Add commit, reload, and rename support to `crates/modal-rs/src/volume.rs`.
- [ ] Add any needed option/result structs and tests.
- [ ] Update the crate exports and surface spec if new public types are introduced.

## Surprises & Discoveries

- Observation: Volume file operations are already one of the most complete domains in the Rust crate.
  Evidence: `crates/modal-rs/src/volume.rs` already covers create, delete, list, file list, upload, download, copy, and remove.
- Observation: The remaining missing volume features are concentrated in a small set of lifecycle RPCs.
  Evidence: `crates/modal-rs/src/api.proto` includes `VolumeCommit`, `VolumeReload`, and `VolumeRename`.
- Observation: `modal-go` currently exposes only a subset of the overall proto volume surface, so the protobuf file is the more complete source of truth here.
  Evidence: audited `go/volume.go` is narrower than `api.proto`.

## Decision Log

- Decision: Keep this work as a small standalone plan rather than folding it into the broader storage plan.
  Rationale: The missing features are tightly scoped, directly adjacent to the existing `VolumeService`, and can be landed independently without new modules.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: volume lifecycle is close to parity but lacks the last administrative methods. Completion means `VolumeService` can perform the full expected lifecycle of a named or ephemeral volume within the existing Rust object model.

## Context and Orientation

`crates/modal-rs/src/volume.rs` already contains the full public `Volume` and `VolumeService` implementation. It uses typed option structs, helper methods, and unit tests in the same file. This plan should stay inside that file unless a tiny shared helper extraction is needed. The relevant protobuf request types are `VolumeCommitRequest`, `VolumeReloadRequest`, and `VolumeRenameRequest` in `crates/modal-rs/src/api.proto`.

In this context, “commit” means persisting staged changes in the volume, “reload” means refreshing mounted state in running containers, and “rename” means changing the deployment name for a volume object.

## Plan of Work

Add additive `VolumeService` methods for commit, reload, and rename. Reuse the existing validation style for empty identifiers and inconsistent option combinations. If any RPC returns useful result metadata, add a narrow result struct rather than leaking the generated proto type into the public API.

After the methods land, add unit tests for request construction and any validation logic, then update `docs/product-specs/modal-rs-surface.md` if the surface gains new public types beyond the methods themselves.

## Concrete Steps

Run from repository root `/Users/mish/sandboxes/modal-rs`.

    rg -n 'VolumeCommit|VolumeReload|VolumeRename' crates/modal-rs/src/api.proto
    sed -n '515,1120p' crates/modal-rs/src/volume.rs

After implementation:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release

## Validation and Acceptance

Acceptance is met when a Rust user can call typed `VolumeService` methods to commit, reload, and rename a volume, and when those methods are covered by unit tests and pass the standard crate quality gates.

## Idempotence and Recovery

This is additive work in one existing file. If a method signature changes during implementation, update all related tests and exports in the same change. If a live verification step is added and cannot run without credentials, keep it ignored and rely on offline tests for mandatory validation.

## Artifacts and Notes

    Remaining volume RPCs in scope:
    - VolumeCommit
    - VolumeReload
    - VolumeRename

## Interfaces and Dependencies

Expected files and surfaces:

- `crates/modal-rs/src/volume.rs`
- `crates/modal-rs/src/lib.rs`
- `docs/product-specs/modal-rs-surface.md`

The public API should remain an additive extension of `VolumeService` and should not require new top-level namespaces.
