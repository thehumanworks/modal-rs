# Images, Mounts, And Shared Storage Parity

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this work lands, Rust users will be able to work with the missing image and storage primitives needed for broader parity: authenticated registry images, explicit mount objects, cloud bucket mounts, and shared storage exposed as a Rust equivalent of Python’s `NetworkFileSystem`. The result should unblock later app-authoring and sandbox features that need these object types as inputs.

## Progress

- [x] (2026-03-07 12:09Z) Identified missing image, mount, cloud bucket, and shared-volume capability groups.
- [ ] Extend `crates/modal-rs/src/image.rs` with authenticated registry helpers and any missing image lifecycle methods.
- [ ] Add `mount.rs` for explicit `Mount` support if the SDK chooses to expose it.
- [ ] Add `cloud_bucket_mount.rs` for typed cloud bucket mount configuration.
- [ ] Add `network_file_system.rs` as the Rust public wrapper for `SharedVolume*` RPCs.
- [ ] Update affected callers, exports, tests, and docs.

## Surprises & Discoveries

- Observation: `modal-go` already exposes AWS ECR, GCP Artifact Registry, and cloud bucket mount helpers.
  Evidence: `modal-labs/modal-client` `go/image.go` and `go/cloud_bucket_mount.go`.
- Observation: Python exposes shared-volume functionality under the public name `NetworkFileSystem`, not `SharedVolume`.
  Evidence: `modal-labs/modal-client` `py/modal/network_file_system.py`.
- Observation: The current Rust image surface supports only public registry tags plus Dockerfile-style mutations; no mount or shared-storage object exists publicly.
  Evidence: `crates/modal-rs/src/image.rs` and `crates/modal-rs/src/lib.rs`.

## Decision Log

- Decision: Expose `SharedVolume*` under a Rust public name that matches product language, likely `NetworkFileSystem`, while documenting the proto name.
  Rationale: Python already sets user expectations around `NetworkFileSystem`, and the proto comment explicitly says shared volume corresponds to the current API name.
  Date/Author: 2026-03-07 / Codex
- Decision: Keep explicit `Mount` support in scope even if Python marks it deprecated.
  Rationale: The protobuf API and parity audit still show mount objects, and Rust currently has no equivalent packaging primitive.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: Rust has basic image building but no first-class mount or shared-storage object model. Completion means the crate exposes the missing storage and image primitives needed by higher-level parity work.

## Context and Orientation

`crates/modal-rs/src/image.rs` already contains image mutation helpers and the build flow. New image registry helpers should extend that file rather than creating a parallel image module. The protobuf definitions for this plan live in `crates/modal-rs/src/api.proto` under `Image*`, `Mount*`, `SharedVolume*`, and `CloudBucketMount`. The plan likely needs new modules for `Mount`, `CloudBucketMount`, and the shared-storage object, plus updates to `client.rs` and `lib.rs`.

In this repository, a “mount” means an uploaded package of files attached to Modal workloads. A “shared volume” is the older protobuf name for what the product now presents as `NetworkFileSystem`. A “cloud bucket mount” means credentials and bucket settings that mount external object storage into a workload.

## Plan of Work

Start by extending `image.rs` with authenticated registry helpers that match the proven Go surface. Then add a `network_file_system.rs` module that wraps the `SharedVolume*` RPCs with the Rust object-service pattern used elsewhere in the crate. After that, add explicit `mount.rs` and `cloud_bucket_mount.rs` modules if they are required for user-facing parity and later app-authoring work.

Where multiple names exist between protobufs and product language, prefer the product-facing Rust name and document the translation in comments and docs. Finish by updating `lib.rs`, `client.rs`, and `docs/product-specs/modal-rs-surface.md`.

## Concrete Steps

Run from repository root `/Users/mish/sandboxes/modal-rs`.

    rg -n 'ImageGetOrCreate|MountGetOrCreate|MountPutFile|SharedVolumeGetOrCreate|SharedVolumePutFile|CloudBucketMount' crates/modal-rs/src/api.proto
    sed -n '1,240p' crates/modal-rs/src/image.rs

Reference parity examples only as needed:

    wit rg '^func \\([^)]+\\) [A-Z][A-Za-z0-9_]+' modal-labs/modal-client -g 'go/image.go'
    wit sed -n '1,220p' modal-labs/modal-client py/modal/network_file_system.py

After implementation:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release

## Validation and Acceptance

Acceptance is met when a Rust user can:

- Create image references from authenticated registries.
- Create or look up shared storage under a stable public Rust type.
- Upload or read files through the shared-storage wrapper.
- Build or reference mount objects if the final API keeps them public.
- Configure cloud bucket mounts as typed inputs to future workload APIs.

Tests must validate request construction, response mapping, and any file-upload logic that does not require live Modal credentials.

## Idempotence and Recovery

All modules in this plan are additive. If naming changes are required mid-implementation, keep the protobuf-to-product naming note in the module docs so the surface stays understandable. If `Mount` is ultimately rejected as public API, record that decision and keep any low-level implementation helpers private rather than deleting useful code paths.

## Artifacts and Notes

    Proto families in scope:
    - Image: additional lifecycle and authenticated registry helpers
    - Mount: MountGetOrCreate, MountPutFile
    - SharedVolume: user-facing Rust equivalent of NetworkFileSystem
    - CloudBucketMount: typed mount configuration

## Interfaces and Dependencies

Expected files and surfaces:

- `crates/modal-rs/src/image.rs`
- `crates/modal-rs/src/network_file_system.rs`
- `crates/modal-rs/src/mount.rs`
- `crates/modal-rs/src/cloud_bucket_mount.rs`
- `crates/modal-rs/src/client.rs`
- `crates/modal-rs/src/lib.rs`
- `docs/product-specs/modal-rs-surface.md`

The final public API must choose stable, product-facing names and document any translation from protobuf naming.
