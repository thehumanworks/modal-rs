# Images, Mounts, And Shared Storage Parity

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this work lands, Rust users will be able to work with the missing image and storage primitives needed for broader parity: authenticated registry images, explicit mount objects, cloud bucket mounts, and shared storage exposed as a Rust equivalent of Python’s `NetworkFileSystem`. The result should unblock later app-authoring and sandbox features that need these object types as inputs.

## Progress

- [x] (2026-03-07 12:09Z) Identified missing image, mount, cloud bucket, and shared-volume capability groups.
- [x] (2026-03-07 12:32Z) Read the governing AGENTS files, this ExecPlan, the relevant proto surface, and the existing `image.rs` / `client.rs` / `lib.rs` / `volume.rs` patterns before editing.
- [x] (2026-03-07 12:36Z) Confirmed upstream parity shape from official Modal Go/Python sources for authenticated registry helpers, cloud bucket validation, and `NetworkFileSystem` naming.
- [x] (2026-03-07 17:44Z) Extended `crates/modal-rs/src/image.rs` with authenticated registry constructors for static credentials, AWS ECR, and GCP Artifact Registry.
- [x] (2026-03-07 17:44Z) Added `mount.rs` with typed mount lookup/build/create flows and checksum-based file upload support via `MountPutFile`.
- [x] (2026-03-07 17:44Z) Added `cloud_bucket_mount.rs` as a typed validated config wrapper over the protobuf `CloudBucketMount` message.
- [x] (2026-03-07 17:44Z) Added `network_file_system.rs` as the public Rust wrapper for `SharedVolume*` RPCs, including ephemeral lifecycle and file read/write/list/remove helpers.
- [x] (2026-03-07 17:44Z) Wired the new surface through `client.rs` / `lib.rs`, updated architecture/product/AGENTS docs, and passed the full cargo verification sequence.

## Surprises & Discoveries

- Observation: `modal-go` already exposes AWS ECR, GCP Artifact Registry, and cloud bucket mount helpers.
  Evidence: `modal-labs/modal-client` `go/image.go` and `go/cloud_bucket_mount.go`.
- Observation: Python exposes shared-volume functionality under the public name `NetworkFileSystem`, not `SharedVolume`.
  Evidence: `modal-labs/modal-client` `py/modal/network_file_system.py`.
- Observation: The current Rust image surface supports only public registry tags plus Dockerfile-style mutations; no mount or shared-storage object exists publicly.
  Evidence: `crates/modal-rs/src/image.rs` and `crates/modal-rs/src/lib.rs`.
- Observation: Modal's public SDKs validate cloud bucket mounts locally before any RPC call by requiring `requester_pays` mounts to carry credentials and requiring `key_prefix` to end with `/`.
  Evidence: `modal-labs/libmodal` `modal-go/cloud_bucket_mount.go` and `modal-labs/modal-client` `py/modal/cloud_bucket_mount.py`.
- Observation: Authenticated registry parity in Go uses three explicit entry points: generic static credentials, AWS ECR, and GCP Artifact Registry.
  Evidence: `modal-labs/libmodal` `modal-go/image.go`.
- Observation: The protobuf surface still uses `SharedVolume*` and a dedicated blob store API, so large mount/network-file-system payloads need an internal upload/download helper instead of trying to inline all bytes through one object wrapper.
  Evidence: `crates/modal-rs/src/api.proto` `SharedVolumePutFile`, `SharedVolumeGetFile`, `MountPutFile`, `BlobCreate`, and `BlobGet`.

## Decision Log

- Decision: Expose `SharedVolume*` under a Rust public name that matches product language, likely `NetworkFileSystem`, while documenting the proto name.
  Rationale: Python already sets user expectations around `NetworkFileSystem`, and the proto comment explicitly says shared volume corresponds to the current API name.
  Date/Author: 2026-03-07 / Codex
- Decision: Keep explicit `Mount` support in scope even if Python marks it deprecated.
  Rationale: The protobuf API and parity audit still show mount objects, and Rust currently has no equivalent packaging primitive.
  Date/Author: 2026-03-07 / Codex
- Decision: Mirror Go's authenticated image helpers with dedicated Rust constructors for static credentials, AWS ECR, and GCP Artifact Registry instead of exposing a raw registry-auth enum.
  Rationale: That preserves typed, product-facing ergonomics while avoiding a thin wrapper around generated protobuf enums.
  Date/Author: 2026-03-07 / Codex
- Decision: Expose `CloudBucketMount` as a typed configuration object with validation and internal proto conversion, not as a client service.
  Rationale: The protobuf surface defines a configuration message rather than CRUD RPCs, and future workload APIs will need a reusable typed input more than a standalone service namespace.
  Date/Author: 2026-03-07 / Codex
- Decision: Keep blob upload/download logic in a shared internal helper module (`blob_transfer.rs`) used by both mounts and network file systems.
  Rationale: The proto families use the same checksum/blob-id pattern, and duplicating the large-payload path across modules would make future parity work harder to maintain.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: Rust had basic image building but no first-class mount or shared-storage object model, and no typed cloud bucket mount config or private-registry image constructors.

Completed state: the crate now exposes authenticated image constructors in `image.rs`, typed `Mount` and `MountService` flows in `mount.rs`, typed `NetworkFileSystem` and `NetworkFileSystemService` flows in `network_file_system.rs`, and a validated `CloudBucketMount` config wrapper in `cloud_bucket_mount.rs`. Large mount and network-file-system file transfers share a single internal blob helper in `blob_transfer.rs`.

The naming split between protobuf `SharedVolume*` and product-facing `NetworkFileSystem` is now explicit in code and docs, which should reduce confusion for the later app-authoring and sandbox plans that depend on these storage primitives.

## Context and Orientation

`crates/modal-rs/src/image.rs` already contains image mutation helpers and the build flow. New image registry helpers should extend that file rather than creating a parallel image module. The protobuf definitions for this plan live in `crates/modal-rs/src/api.proto` under `Image*`, `Mount*`, `SharedVolume*`, and `CloudBucketMount`. The plan likely needs new modules for `Mount`, `CloudBucketMount`, and the shared-storage object, plus updates to `client.rs` and `lib.rs`.

In this repository, a “mount” means an uploaded package of files attached to Modal workloads. A “shared volume” is the older protobuf name for what the product now presents as `NetworkFileSystem`. A “cloud bucket mount” means credentials and bucket settings that mount external object storage into a workload.

## Plan of Work

Start by extending `image.rs` with authenticated registry helpers that match the proven Go surface. Then add `cloud_bucket_mount.rs` as the typed config carrier for future workload APIs, because it is independent of the RPC-backed storage objects. After that, add `network_file_system.rs` to wrap the `SharedVolume*` RPCs with the Rust object-service pattern used elsewhere in the crate, and finish with `mount.rs` for explicit mount object creation and upload flows.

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

Observed completion run from `/Users/mish/sandboxes/modal-rs`:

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

Validation completed in this run:

- `cargo clippy -p modal-rs -- -D warnings` completed successfully.
- `cargo test -p modal-rs` passed with 144 unit tests and 6 doctests.
- `cargo build -p modal-rs --release` completed successfully.

## Idempotence and Recovery

All modules in this plan are additive. If naming changes are required mid-implementation, keep the protobuf-to-product naming note in the module docs so the surface stays understandable. If `Mount` is ultimately rejected as public API, record that decision and keep any low-level implementation helpers private rather than deleting useful code paths.

## Artifacts and Notes

    Proto families in scope:
    - Image: additional lifecycle and authenticated registry helpers
    - Mount: MountGetOrCreate, MountPutFile
    - SharedVolume: user-facing Rust equivalent of NetworkFileSystem
    - CloudBucketMount: typed mount configuration

    Implemented Rust surface:
    - `Image::{from_registry_with_static_credentials, from_aws_ecr, from_gcp_artifact_registry}`
    - `ModalClient::{mounts, mount, network_file_systems, network_file_system, cloud_bucket_mount}`
    - `MountService::{from_name, create, build}`
    - `NetworkFileSystemService::{from_name, create, ephemeral, delete, list, list_files, write_file, read_file, remove_file}`
    - `CloudBucketMount::validate`

    Verification snapshot:
    - `cargo clippy -p modal-rs -- -D warnings` -> success
    - `cargo test -p modal-rs` -> `test result: ok. 144 passed; 0 failed; ...`
    - `cargo test -p modal-rs` doctests -> `test result: ok. 6 passed; 0 failed; ...`
    - `cargo build -p modal-rs --release` -> `Finished release profile [optimized] target(s) ...`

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

Change note (2026-03-07): Updated the plan from research-only state to completed implementation state, including the final image/mount/network-file-system/cloud-bucket surface and the passing cargo verification results.
