# Volume Lifecycle Extras Parity

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

This plan is resolved by documenting that the current `VolumeService` stops short of the final lifecycle RPCs in `api.proto`. A maintainer should be able to inspect `crates/modal-rs/src/volume.rs`, `crates/modal-rs/src/lib.rs`, and the completed tracker and see that commit, reload, and rename remain deferred rather than silently unfinished.

## Progress

- [x] (2026-03-07 12:09Z) Isolated the remaining volume lifecycle gaps from the proto audit.
- [x] (2026-03-07 18:29Z) Audited `crates/modal-rs/src/volume.rs`, `crates/modal-rs/src/lib.rs`, and the corresponding `Volume*` RPCs in `crates/modal-rs/src/api.proto`.
- [x] (2026-03-07 18:29Z) Confirmed that `VolumeService` currently exposes create/delete/list/file-transfer helpers but still does not expose commit, reload, or rename.
- [x] (2026-03-07 18:29Z) Closed this plan without implementation and recorded the deferment rationale here and in the umbrella tracker.

## Surprises & Discoveries

- Observation: Volume file operations are already one of the most complete domains in the Rust crate.
  Evidence: `crates/modal-rs/src/volume.rs` already covers create, delete, list, file list, upload, download, copy, and remove.
- Observation: The remaining missing volume features are concentrated in a small set of lifecycle RPCs.
  Evidence: `crates/modal-rs/src/api.proto` includes `VolumeCommit`, `VolumeReload`, and `VolumeRename`.
- Observation: `modal-go` currently exposes only a subset of the overall proto volume surface, so the protobuf file is the more complete source of truth here.
  Evidence: audited `go/volume.go` is narrower than `api.proto`.
- Observation: The gap is even narrower than the original tracker implied; the only remaining missing public volume lifecycle methods are exactly `VolumeCommit`, `VolumeReload`, and `VolumeRename`.
  Evidence: `crates/modal-rs/src/volume.rs` has no methods named `commit`, `reload`, or `rename`, while `crates/modal-rs/src/api.proto` defines those three RPCs.

## Decision Log

- Decision: Keep this work as a small standalone plan rather than folding it into the broader storage plan.
  Rationale: The missing features are tightly scoped, directly adjacent to the existing `VolumeService`, and can be landed independently without new modules.
  Date/Author: 2026-03-07 / Codex
- Decision: Close this plan without implementation for the current repository state.
  Rationale: This pass is strictly about aligning the tracker with the shipped surface. The volume lifecycle extras are still absent, so the truthful action is to record that deferment rather than leave an implied in-flight implementation.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: volume lifecycle was close to parity but still lacked the last three administrative methods.

Closed state: `VolumeService` remains one of the more complete domains in the crate, but commit, reload, and rename are still absent from the public surface. This plan now records that narrow deferred gap explicitly.

## Context and Orientation

`crates/modal-rs/src/volume.rs` already contains the public `Volume` and `VolumeService` implementation, including the existing create/list/upload/download/copy/remove flows. The relevant missing request types are `VolumeCommitRequest`, `VolumeReloadRequest`, and `VolumeRenameRequest` in `crates/modal-rs/src/api.proto`.

In this context, “commit” means persisting staged changes in the volume, “reload” means refreshing mounted state in running containers, and “rename” means changing the deployment name for a volume object.

## Plan of Work

No Rust source changes are taken in this closure pass. The work is to verify the gap directly from the repository, record that the APIs remain absent, and move the plan into `docs/exec-plans/completed/`.

## Concrete Steps

Run from repository root `/Users/mish/.codex/worktrees/158a/modal-rs`.

    rg -n 'VolumeCommit|VolumeReload|VolumeRename' crates/modal-rs/src/api.proto
    rg -n 'pub async fn (create|from_name|delete|list|list_files|upload|download|copy|remove)|commit|reload|rename' crates/modal-rs/src/volume.rs
    rg -n 'pub use volume::' crates/modal-rs/src/lib.rs

No cargo quality gates are required in this closure pass because no Rust source changed.

## Validation and Acceptance

Acceptance for this closure pass is met when:

- Repo inspection shows the three lifecycle RPCs still exist in `api.proto`.
- Repo inspection shows the corresponding public Rust methods are still absent.
- This plan and the umbrella tracker now record that narrow missing surface explicitly.

## Idempotence and Recovery

The verification commands are read-only and safe to re-run. If future implementation lands, reopen or supersede this plan and then run the normal cargo verification sequence against the code change.

## Artifacts and Notes

    2026-03-07 18:29Z verification snapshot:
    - `api.proto` still defines `VolumeCommit`, `VolumeReload`, and `VolumeRename`.
    - `volume.rs` exposes existing lifecycle and file-transfer helpers only.
    - `lib.rs` re-exports the current volume surface and no extra lifecycle wrapper types.

## Interfaces and Dependencies

Current verified state:

- `crates/modal-rs/src/volume.rs` remains the sole public home for volume behavior.
- `crates/modal-rs/src/lib.rs` re-exports the existing `Volume` / `VolumeService` API only.
- The missing lifecycle methods are `commit`, `reload`, and `rename`.

Change note (2026-03-07 / Codex): closed this plan without implementation after verifying that the remaining volume lifecycle extras are still absent from the current shipped Rust surface.
