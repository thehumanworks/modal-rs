# Sandbox Snapshots And Connectivity Parity

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this work lands, Rust sandbox support will cover the missing advanced lifecycle features: connect tokens, snapshots and restore, tags, resource usage, and directory/image snapshot helpers. A user should be able to snapshot a sandbox, restore from that snapshot where supported, create connect credentials, and inspect or label running sandboxes through typed Rust APIs.

## Progress

- [x] (2026-03-07 12:09Z) Identified sandbox snapshot and connectivity gaps against proto and `modal-go`.
- [x] (2026-03-07 17:00Z) Moved this ExecPlan from `docs/exec-plans/todo` to `docs/exec-plans/active` and confirmed the worktree started clean with `git status --porcelain`.
- [x] (2026-03-07 17:13Z) Read the full plan plus the required local files: `crates/modal-rs/src/api.proto`, `crates/modal-rs/src/task_command_router.proto`, `crates/modal-rs/src/sandbox.rs`, `crates/modal-rs/src/sandbox_filesystem.rs`, `crates/modal-rs/src/client.rs`, `crates/modal-rs/src/lib.rs`, and `docs/product-specs/modal-rs-surface.md`.
- [x] (2026-03-07 17:24Z) Confirmed against the current Go SDK that connect tokens and directory mount/snapshot helpers are exposed as sandbox methods and return typed wrappers rather than raw protobuf responses.
- [x] (2026-03-07 17:42Z) Extended `crates/modal-rs/src/sandbox.rs` with typed connect-token, resource-usage, tag, polling, snapshot, restore, filesystem-snapshot, and task-router-backed directory helpers.
- [x] (2026-03-07 17:42Z) Added the supporting public types and exports: `SandboxSnapshot`, `SandboxConnectCredentials`, `SandboxConnectTokenOptions`, `SandboxResourceUsage`, `SandboxResourceInfo`, `SandboxRestoreOptions`, `SandboxRestoreNameOverride`, `SandboxSnapshotStatus`, and `SandboxSnapshotWaitResult`.
- [x] (2026-03-07 17:42Z) Extended Task Command Router integration with directory mount and snapshot helpers while preserving existing exec/filesystem behavior.
- [x] (2026-03-07 17:42Z) Added unit tests for request construction, resource-info mapping, directory-path validation, and snapshot state handling.
- [x] (2026-03-07 17:56Z) Updated the public surface docs, architecture notes, and AGENTS knowledge capture for the new sandbox lifecycle APIs.
- [x] (2026-03-07 17:57Z) Ran `cargo fmt --all`, `cargo clippy -p modal-rs -- -D warnings`, `cargo test -p modal-rs`, and `cargo build -p modal-rs --release` successfully.

## Surprises & Discoveries

- Observation: The current Rust sandbox surface already covers exec, filesystem, logs, wait, tunnels, and SSH helpers, but not snapshots or connect tokens.
  Evidence: `crates/modal-rs/src/sandbox.rs`.
- Observation: `modal-go` already exposes connect-token creation, sandbox polling, snapshot filesystem, mount image, snapshot directory, and tags.
  Evidence: `modal-labs/modal-client` `go/sandbox.go`.
- Observation: Python exposes `SandboxSnapshot` as its own object type, which suggests snapshots should not be treated as opaque strings in Rust.
  Evidence: `modal-labs/modal-client` `py/modal/snapshot.py`.
- Observation: `SandboxInfo` already receives `tags`, `resource_info`, and `regions` from the control plane, but the current Rust mapper drops them.
  Evidence: `crates/modal-rs/src/api.proto` `SandboxInfo` fields 6/9/10 and `crates/modal-rs/src/sandbox.rs` `sandbox_list_inner`.
- Observation: `SandboxRestoreRequest` uses a tri-state name override enum, so `Option<String>` alone would lose the distinction between “leave unspecified” and “explicitly clear the restored name”.
  Evidence: `crates/modal-rs/src/api.proto` `SandboxRestoreRequest.SandboxNameOverrideType`.
- Observation: The control plane also exposes `SandboxSnapshotFsAsync*`, but the current public parity target only requires a synchronous filesystem snapshot helper plus typed checkpoint snapshot/restore support.
  Evidence: `crates/modal-rs/src/api.proto` `SandboxSnapshotFsAsyncRequest` / `SandboxSnapshotFsAsyncGetRequest` and `modal-labs/modal-client` `go/sandbox.go`.
- Observation: Checkpoint snapshots require a separate create-time opt-in on the sandbox definition; filesystem image snapshots do not.
  Evidence: `crates/modal-rs/src/api.proto` `Sandbox.enable_snapshot` comment and `crates/modal-rs/src/sandbox.rs` `SandboxOptions::with_enable_snapshot`.

## Decision Log

- Decision: Add a dedicated snapshot type if snapshot identifiers escape user-facing APIs.
  Rationale: Python and the proto both treat snapshots as first-class resources rather than anonymous strings.
  Date/Author: 2026-03-07 / Codex
- Decision: Keep Task Command Router directory mount/snapshot helpers in scope for this plan.
  Rationale: `modal-go` uses those operations to provide user-facing sandbox directory snapshot behavior, and Rust already depends on the same router for exec.
  Date/Author: 2026-03-07 / Codex
- Decision: Model sandbox-restore naming with an explicit enum rather than a bare `Option<String>`.
  Rationale: The proto carries three states (`UNSPECIFIED`, `NONE`, `STRING`) and the Rust API should preserve that contract instead of collapsing it.
  Date/Author: 2026-03-07 / Codex
- Decision: Keep the new snapshot type inside `crates/modal-rs/src/sandbox.rs` unless implementation forces a separate module.
  Rationale: The snapshot RPCs are sandbox-scoped, the current sandbox file already owns lifecycle operations, and a separate module would add indirection without reducing coupling yet.
  Date/Author: 2026-03-07 / Codex
- Decision: Leave `SandboxSnapshotFsAsync*` unwrapped for now and expose the synchronous filesystem snapshot helper instead.
  Rationale: The user-visible capability required by this plan is already covered by `snapshot_filesystem`, while the async image-snapshot path would require a second handle type without adding restore/connectivity functionality.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: sandboxes were one of the stronger Rust domains, but advanced lifecycle features were still missing. Final state: the crate now exposes typed sandbox connect-token creation, tag get/set, resource-usage lookup, snapshot create/get/poll/wait/restore flows, synchronous filesystem snapshots, and task-router-backed directory mount/snapshot helpers without regressing existing exec or filesystem behavior. Checkpoint snapshot/restore is now explicitly opt-in at sandbox creation through `SandboxOptions::with_enable_snapshot(true)`, matching the proto contract.

The main intentional omission is the async filesystem-snapshot polling pair (`SandboxSnapshotFsAsync*`). That omission is documented because the synchronous helper already covers the user-facing “snapshot sandbox filesystem into an image” capability required by this plan, while the checkpoint-style sandbox snapshot object now covers restore-oriented workflows directly.

## Context and Orientation

`crates/modal-rs/src/sandbox.rs` is large and already owns most sandbox behavior, so new public methods should extend that file unless a new snapshot-specific module is clearly cleaner. `crates/modal-rs/src/task_command_router.proto` defines `TaskMountDirectory` and `TaskSnapshotDirectory`, and `crates/modal-rs/src/api.proto` defines the `Sandbox*` control-plane RPCs. The existing filesystem helper in `crates/modal-rs/src/sandbox_filesystem.rs` is a useful reference for task-router access.

A “connect token” is a credential payload that lets an external client connect to a running sandbox. A “snapshot” is a saved filesystem or memory state from a sandbox that can later be inspected or restored.

## Plan of Work

Add additive option/result structs and service methods for `SandboxCreateConnectToken`, resource usage, tags, snapshot create/get/wait flows, and restore. Where the API naturally returns a snapshot identifier, introduce a dedicated Rust wrapper or result type rather than exposing raw strings everywhere.

Then extend the task-router integration to support directory mount and directory snapshot helpers similar to Go’s `MountImage` and `SnapshotDirectory`. Keep the higher-level methods on `Sandbox` and `SandboxService` so the public surface remains discoverable.

## Concrete Steps

Run from repository root `/Users/mish/.codex/worktrees/d32f/modal-rs`.

    rg -n 'SandboxCreateConnectToken|SandboxGetResourceUsage|SandboxRestore|SandboxSnapshot|SandboxTags|TaskMountDirectory|TaskSnapshotDirectory' crates/modal-rs/src/api.proto crates/modal-rs/src/task_command_router.proto
    sed -n '1165,1500p' crates/modal-rs/src/sandbox.rs
    sed -n '1,240p' crates/modal-rs/src/sandbox_filesystem.rs

Use Go only for user-facing behavior targets:

    wit rg '^func \\([^)]+\\) [A-Z][A-Za-z0-9_]+' modal-labs/modal-client -g 'go/sandbox.go'

After implementation:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release

## Validation and Acceptance

Acceptance is met when a Rust user can:

- Create sandbox connect credentials through a typed method.
- Get and set sandbox tags.
- Inspect resource usage.
- Create snapshots, poll or wait for them, and restore from a snapshot where supported.
- Trigger directory mount or snapshot helpers backed by Task Command Router.

Tests must cover request construction and result mapping for these flows. If live snapshot behavior is covered, use ignored tests.

## Idempotence and Recovery

Because `sandbox.rs` is already large, keep new helpers narrowly scoped and favor private helper functions over broad rewrites. If a snapshot type is added and later renamed, leave a compatibility alias only if it materially reduces churn; otherwise update exports and docs in one change. If task-router helpers fail mid-implementation, keep existing exec behavior untouched and gate the new helpers behind dedicated tests.

## Artifacts and Notes

    Implemented public sandbox additions:
    - `Sandbox::create_connect_token` / `SandboxService::create_connect_token`
    - `Sandbox::resource_usage` / `SandboxService::resource_usage`
    - `Sandbox::get_tags` / `set_tags`
    - `Sandbox::snapshot`, `SandboxSnapshot::from_id`, `poll`, `wait`, `restore`
    - `Sandbox::snapshot_filesystem`
    - `Sandbox::mount_directory`
    - `Sandbox::snapshot_directory`
    - `Sandbox::poll`
    - `SandboxOptions::with_enable_snapshot(true)` to opt into checkpoint snapshot/restore support

    Verification snapshot:
    - `cargo fmt --all`
    - `cargo clippy -p modal-rs -- -D warnings`
    - `cargo test -p modal-rs`
    - `cargo build -p modal-rs --release`

## Interfaces and Dependencies

Expected files and surfaces:

- `crates/modal-rs/src/sandbox.rs`
- `crates/modal-rs/src/sandbox_filesystem.rs`
- `crates/modal-rs/src/client.rs`
- `crates/modal-rs/src/lib.rs`
- `crates/modal-rs/src/task_command_router.proto`
- `docs/product-specs/modal-rs-surface.md`

The public surface must remain additive to the existing sandbox API and should prefer typed result structs over raw protobuf messages.

Change note (2026-03-07): Updated the plan after pickup to reflect the move into `active`, the completed inspection pass, the implemented sandbox lifecycle surface, the intentional async-filesystem-snapshot omission, and the successful quality-gate results.
