# modalrs Storage And Sandbox File Management

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this work lands, `modalrs` will have a complete storage-management surface for named volumes, network file systems, and files inside running sandboxes. Users will be able to create, list, rename, delete, upload, download, copy, remove, and inspect storage objects from the CLI, and they will be able to move files between a running sandbox and the local machine, including directory download as a zip archive when that is the most practical local artifact.

The goal is not just command coverage. The SDK must provide the reusable abstractions that make the CLI reliable: richer volume and sandbox filesystem helpers, a shared download/upload implementation where it makes sense, and a clear split between persistent storage objects (`Volume`, `NetworkFileSystem`) and ephemeral filesystem access through a running sandbox.

## Progress

- [x] (2026-03-08 03:32Z) Read the current Rust storage surfaces in `crates/modal-rs/src/volume.rs`, `crates/modal-rs/src/network_file_system.rs`, and `crates/modal-rs/src/sandbox_filesystem.rs`.
- [x] (2026-03-08 03:32Z) Read the current `modalrs-cli` storage handlers in `crates/modalrs-cli/src/cli.rs` and `crates/modalrs-cli/src/ops/mod.rs`.
- [x] (2026-03-08 03:32Z) Confirmed upstream Python CLI and SDK behavior from `modal-labs/modal-client` `py/modal/cli/volume.py`, `py/modal/cli/network_file_system.py`, `py/modal/cli/_download.py`, `py/modal/file_io.py`, and `py/test/sandbox_fs_test.py`.
- [x] (2026-03-08 03:32Z) Identified the current local gaps: missing volume lifecycle commands, no CLI for network file systems, and a very thin sandbox filesystem wrapper.
- [ ] Expand the SDK storage abstractions where the CLI currently lacks the needed primitives, especially for sandbox filesystem read/write/copy flows.
- [ ] Extend `modalrs volume` to cover lifecycle and richer content-management parity.
- [ ] Add `modalrs nfs` or an equivalent clearly named command family for `NetworkFileSystem`.
- [ ] Add a sandbox filesystem command family that can list, get, put, mkdir, and remove paths inside a running sandbox, with zip export for directory downloads.
- [ ] Add offline unit tests plus ignored live integration tests that prove create/upload/list/download/remove flows and clean up all resources.
- [ ] Update docs and AGENTS notes with the final storage-management contract.

## Surprises & Discoveries

- Observation: `modalrs-cli` already supports the core content operations for volumes (`list`, `ls`, `get`, `put`, `rm`, `cp`) but not the management operations that Python exposes (`create`, `delete`, `rename`, `dashboard`).
  Evidence: `crates/modalrs-cli/src/cli.rs` and `crates/modalrs-cli/src/ops/mod.rs`.
- Observation: The SDK already has typed `VolumeService::commit`, `reload`, and `rename`, but the CLI does not expose them.
  Evidence: `crates/modal-rs/src/volume.rs`.
- Observation: The SDK already has a public `NetworkFileSystem` surface, but the CLI exposes no corresponding command family.
  Evidence: `crates/modal-rs/src/network_file_system.rs` versus `crates/modalrs-cli/src/cli.rs`.
- Observation: The current Rust `SandboxFilesystem` wrapper only exposes `open`, `ls`, `mkdir`, and `rm`, with `ls` returning path strings only. Python's higher-level sandbox filesystem surface adds direct read/copy helpers that are much closer to CLI needs.
  Evidence: `crates/modal-rs/src/sandbox_filesystem.rs` versus `modal-labs/modal-client` `py/modal/file_io.py` and `py/test/sandbox_fs_test.py`.
- Observation: Python shares most of its local download logic between volumes and network file systems through a common helper, and it supports writing file contents directly to stdout when the local destination is `-`.
  Evidence: `modal-labs/modal-client` `py/modal/cli/_download.py`, `py/modal/cli/volume.py`, and `py/modal/cli/network_file_system.py`.
- Observation: Python storage UX is intentionally split: `volume` for persistent `modal.Volume`, hidden `nfs` for `modal.NetworkFileSystem`, and generic container/sandbox commands for running filesystem access.
  Evidence: `modal-labs/modal-client` `py/modal/cli/entry_point.py`, `py/modal/cli/volume.py`, `py/modal/cli/network_file_system.py`, and `py/modal/cli/container.py`.

## Decision Log

- Decision: Extend the existing `modalrs volume` family instead of replacing it with a new storage umbrella command.
  Rationale: The command already exists locally, and Python users already expect a dedicated volume namespace.
  Date/Author: 2026-03-08 / Codex
- Decision: Expose `NetworkFileSystem` as a first-class CLI family under `modalrs nfs`.
  Rationale: The SDK already uses the product-facing name, and Python already has an `nfs` CLI family even if it is currently hidden in help.
  Date/Author: 2026-03-08 / Codex
- Decision: Satisfy the user's "sandbox volume contents" request with generic sandbox filesystem commands that operate on any path inside a running sandbox, including mounted volume paths.
  Rationale: That is more powerful than a volume-mount-only abstraction and matches the capabilities of the underlying SDK.
  Date/Author: 2026-03-08 / Codex
- Decision: Add zip export as a local packaging option for directory download rather than trying to ask Modal to create archives server-side.
  Rationale: The existing SDK can already enumerate and read files; zip packaging is a local concern and avoids introducing server-side assumptions.
  Date/Author: 2026-03-08 / Codex
- Decision: Add shared CLI-side download/upload helpers for volume, NFS, and sandbox paths instead of keeping each family's recursion and local-path logic separate.
  Rationale: The current volume logic in `ops/mod.rs` is already close to a reusable helper, and three independent implementations will drift quickly.
  Date/Author: 2026-03-08 / Codex

## Outcomes & Retrospective

Initial state: `modalrs volume` covers only part of the Python CLI surface, `modalrs` has no CLI for network file systems, and the sandbox filesystem wrapper is too low-level for robust file-management commands.

Target state: `modalrs` has:

- full volume lifecycle and file-management commands,
- a first-class NFS command family with matching file operations,
- sandbox filesystem commands suitable for managing mounted-volume contents inside a running sandbox,
- shared local transfer helpers that can write files, directories, or zip archives safely.

The final retrospective should call out whether the sandbox filesystem gained metadata-aware listing or remained path-only, and whether stdout streaming for file download shipped for all three storage families.

## Context and Orientation

Persistent storage objects live in the SDK under `crates/modal-rs/src/volume.rs` and `crates/modal-rs/src/network_file_system.rs`. Those modules already handle remote list/get/put/remove/copy behavior and large-payload blob transfers. The current CLI volume handlers live inline inside `crates/modalrs-cli/src/cli.rs`, while the operational logic lives in the already-large `crates/modalrs-cli/src/ops/mod.rs`.

Running-container filesystem access is different. The Rust SDK surface for that is `crates/modal-rs/src/sandbox_filesystem.rs`, which wraps the `ContainerFilesystemExec` RPC family. Today it is intentionally thin: open a remote file, read/write raw bytes through a file descriptor, list directory paths, create directories, and remove paths. It does not yet provide the higher-level helpers the CLI needs for direct file copy, text reads, or recursive download/upload.

In this plan, "volume" means a named `modal.Volume` object. "NFS" means the product-facing `NetworkFileSystem` object backed by `SharedVolume*` protobufs. "Sandbox filesystem" means the live filesystem inside a running sandbox, which includes any volumes mounted into that sandbox.

The most relevant files are:

    crates/modal-rs/src/volume.rs
    crates/modal-rs/src/network_file_system.rs
    crates/modal-rs/src/sandbox_filesystem.rs
    crates/modal-rs/src/sandbox.rs
    crates/modalrs-cli/src/cli.rs
    crates/modalrs-cli/src/ops/mod.rs
    modal-labs/modal-client py/modal/cli/volume.py
    modal-labs/modal-client py/modal/cli/network_file_system.py
    modal-labs/modal-client py/modal/cli/_download.py
    modal-labs/modal-client py/modal/file_io.py
    modal-labs/modal-client py/test/sandbox_fs_test.py

## Plan of Work

Begin by extracting reusable local-transfer helpers out of `crates/modalrs-cli/src/ops/mod.rs`. Create a dedicated module such as `crates/modalrs-cli/src/ops/files.rs` or `storage.rs` that owns local path validation, recursive local file discovery, safe overwrite behavior, stdout streaming for file downloads, and optional zip creation for downloaded directories. Move the current volume-specific helpers there first so later NFS and sandbox commands can reuse them.

Next, extend the SDK where the CLI is currently underpowered. Add higher-level helpers to `crates/modal-rs/src/sandbox_filesystem.rs` for reading a whole file, writing a whole file, copying a remote file to a local path, and uploading local bytes to a remote path. If the final CLI needs recursive sandbox directory download, add a higher-level tree-walk abstraction that uses repeated `ls` calls and path joins. If the underlying RPC surface cannot distinguish files from directories directly, record that limitation in the plan and implement the minimal behavior needed for CLI correctness.

After the SDK helpers exist, extend `modalrs volume` with management operations. Add `create`, `delete`, and `rename` to `crates/modalrs-cli/src/cli.rs` and back them with thin typed wrappers in the ops layer that reuse the existing SDK methods. Then add a new `nfs` command family that mirrors Python's create/list/ls/get/put/rm/delete flows using the existing `NetworkFileSystemService`.

Finally, add a sandbox filesystem command family, preferably nested under `modalrs sandbox fs` or `modalrs sandbox files`, with `ls`, `get`, `put`, `rm`, and `mkdir`. The `get` command must support directory download; when `--zip` is set it should create a local zip archive instead of a directory tree. Keep the commands explicit about targeting a running sandbox ID and operating on remote absolute paths.

## Concrete Steps

Run all commands from `/Users/mish/sandboxes/modal-rs`.

Key inspection commands:

    sed -n '1,240p' crates/modal-rs/src/volume.rs
    sed -n '1,240p' crates/modal-rs/src/network_file_system.rs
    sed -n '1,240p' crates/modal-rs/src/sandbox_filesystem.rs
    sed -n '240,920p' crates/modalrs-cli/src/cli.rs
    sed -n '513,700p' crates/modalrs-cli/src/ops/mod.rs
    wit sed -n '1,340p' modal-labs/modal-client py/modal/cli/volume.py
    wit sed -n '1,260p' modal-labs/modal-client py/modal/cli/network_file_system.py
    wit sed -n '1,220p' modal-labs/modal-client py/modal/cli/_download.py

Expected user-facing commands after implementation:

    cargo run -p modalrs-cli -- volume create my-vol
    cargo run -p modalrs-cli -- volume rename my-vol my-renamed-vol
    cargo run -p modalrs-cli -- volume get my-vol /data dump-dir
    cargo run -p modalrs-cli -- volume get my-vol /data dump.zip --zip
    cargo run -p modalrs-cli -- nfs create my-nfs
    cargo run -p modalrs-cli -- nfs put my-nfs ./local-dir /remote-dir
    cargo run -p modalrs-cli -- sandbox fs ls sb-123 /mnt/data
    cargo run -p modalrs-cli -- sandbox fs get sb-123 /mnt/data backup.zip --zip
    cargo run -p modalrs-cli -- sandbox fs put sb-123 ./restore-dir /mnt/data

Expected results:

- `volume create` and `nfs create` print a created object ID or name confirmation.
- `volume get` and `sandbox fs get` can download either a single file or a directory tree.
- When `--zip` is passed for a directory, the local output is a zip archive rather than a directory.
- `sandbox fs` commands operate on mounted-volume paths without needing a separate "sandbox volume" concept.

Repository verification commands:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release
    cargo clippy -p modalrs-cli -- -D warnings
    cargo test -p modalrs-cli
    cargo build -p modalrs-cli --release

Live validation commands to add before completion:

    cargo test -p modalrs-cli volume_roundtrip_cli -- --ignored --exact
    cargo test -p modalrs-cli nfs_roundtrip_cli -- --ignored --exact
    cargo test -p modalrs-cli sandbox_fs_roundtrip_cli -- --ignored --exact

Those ignored integration tests should create temporary storage objects, upload files, list them, download them back, verify contents locally, and clean up every created volume, NFS, app, and sandbox.

## Validation and Acceptance

Acceptance is met when:

- `modalrs volume` covers at least create, list, ls, get, put, rm, cp, rename, and delete.
- `modalrs nfs` covers at least create, list, ls, get, put, rm, and delete.
- `modalrs sandbox fs` can list, download, upload, remove, and create directories inside a running sandbox.
- Downloading a directory can produce either a local directory tree or a zip archive when requested.
- Upload and download flows preserve file contents correctly and fail cleanly on overwrite or missing-path cases.

Offline validation must include unit tests for path normalization, recursive local file collection, zip packaging, overwrite protection, and CLI parsing. Live validation must cover real Modal round-trips for volume, NFS, and sandbox filesystem operations because these are runtime integration paths.

The final implementation report must state whether validation was automated or manual, the exact commands run, the observed result, the resources created, and the cleanup result. If one of the live flows cannot yet be automated, say so explicitly and record the missing harness gap.

## Idempotence and Recovery

Volume and NFS create/delete commands are destructive, so their live tests must use deterministic throwaway names with a timestamp suffix and must delete them in `drop`/`finally` cleanup paths. Directory download and zip creation must write to temporary local paths first and then atomically rename on success so failed downloads do not leave half-written artifacts behind.

For sandbox filesystem uploads and downloads, keep local overwrite behavior explicit with `--force` or equivalent flags. If a recursive sandbox walk proves unreliable because the backend does not expose enough metadata, do not ship a guessy implementation. Instead, narrow the scope to file-only copy plus path-only listing, update this plan immediately, and record the limitation in docs and acceptance notes.

## Artifacts and Notes

Current local storage snapshot:

    modalrs volume currently has:
    - list / ls / get / put / rm / cp
    Missing:
    - create / delete / rename
    - NFS CLI family
    - sandbox filesystem CLI family

Current local SDK snapshot:

    VolumeService already has:
    - create / list / get_file / upload / remove / copy / commit / reload / rename
    NetworkFileSystemService already has:
    - create / list / list_files / write_file / read_file / remove_file / delete
    SandboxFilesystem currently has only:
    - open / ls / mkdir / rm

Current implementation status for this plan:

    Planning only. No code changes or validation commands have been run yet.

## Interfaces and Dependencies

The final CLI surface must include:

- Expanded `volume` subcommands in `crates/modalrs-cli/src/cli.rs`.
- A new `nfs` command family in `crates/modalrs-cli/src/cli.rs`.
- A new sandbox filesystem command family under `sandbox`.
- Shared transfer helpers in a dedicated ops module rather than further growth inside `ops/mod.rs`.

The final SDK surface must include the helpers required by the CLI:

- Existing typed `VolumeService` and `NetworkFileSystemService` methods should remain the authoritative backend for persistent storage operations.
- `crates/modal-rs/src/sandbox_filesystem.rs` should grow whole-file read/write and local copy helpers if the CLI needs them.
- `crates/modal-rs/src/lib.rs` must re-export any new public sandbox filesystem types or helper result structs.

Prescriptive implementation details:

- Reuse the existing blob-transfer-backed download/upload logic for volumes and NFS where possible; do not create a second large-file transport.
- Keep local zip creation on the CLI side using a Rust zip crate or a small internal helper. Do not rely on shelling out to `zip`.
- Prefer path arguments that are explicit and absolute for sandbox filesystem commands to avoid ambiguity with local paths.

Change note (2026-03-08): Initial ExecPlan created from local storage-surface review and upstream Python volume/NFS/sandbox-filesystem research.
