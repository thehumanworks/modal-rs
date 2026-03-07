# App Lifecycle And Environments Parity

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this work lands, Rust SDK users will be able to manage the full app and environment lifecycle from `modal-rs`, not just create/look up apps and stream logs. They should be able to list apps, publish or deploy an app, stop or roll back a deployment, inspect app tags and objects, and create/update/delete environments, then verify the new surface through typed service methods and crate tests.

## Progress

- [x] (2026-03-07 12:09Z) Captured missing app and environment capability groups from `api.proto` and the parity audit.
- [x] (2026-03-07 13:16Z) Moved this ExecPlan from `docs/exec-plans/todo/` to `docs/exec-plans/active/` and confirmed the implementation scope against the current protobuf surface.
- [x] (2026-03-07 13:16Z) Added typed app lifecycle structs, service methods, and offline mapping tests in `crates/modal-rs/src/app.rs`.
- [x] (2026-03-07 13:16Z) Added environment create/get-or-create/update/delete support and offline mapping tests in `crates/modal-rs/src/environment.rs`.
- [x] (2026-03-07 13:16Z) Re-exported the new public surface from `crates/modal-rs/src/lib.rs`.
- [x] (2026-03-07 13:16Z) Updated `docs/product-specs/modal-rs-surface.md` to reflect the expanded lifecycle and environment APIs.
- [x] (2026-03-07 13:22Z) Ran `cargo fmt --all`, `cargo clippy -p modal-rs -- -D warnings`, `cargo test -p modal-rs`, and `cargo build -p modal-rs --release`; fixed the only two compile issues (an unused import and an invalid `Eq` derive) in one pass and reran the gates successfully.

## Surprises & Discoveries

- Observation: `AppService` currently supports only `from_name`, `create`, and log streaming.
  Evidence: `crates/modal-rs/src/app.rs`.
- Observation: `EnvironmentService` currently supports only `list`.
  Evidence: `crates/modal-rs/src/environment.rs`.
- Observation: The protobuf service includes app deployment history, publish, deploy, stop, tag, object, rollback, and environment create/update/delete operations.
  Evidence: `crates/modal-rs/src/api.proto` `App*` and `Environment*` RPCs.
- Observation: Prost maps `google.protobuf.StringValue` fields in `EnvironmentUpdateRequest` to `Option<String>`, so no wrapper-specific conversion helper is required.
  Evidence: `target/debug/build/modal-rs-*/out/modal.client.rs` generated `EnvironmentUpdateRequest`.
- Observation: Recent Modal clients set `AppGetObjectsRequest.only_class_function = true` to avoid placeholder method functions.
  Evidence: inline proto comment on `AppGetObjectsRequest.only_class_function` in `crates/modal-rs/src/api.proto`.

## Decision Log

- Decision: Keep app and environment work in one plan.
  Rationale: Most app lifecycle operations require explicit environment selection and should be designed together.
  Date/Author: 2026-03-07 / Codex
- Decision: Model new operations as additive service methods on `AppService` and `EnvironmentService` rather than creating a new management namespace.
  Rationale: This matches the current crate structure and keeps discoverability in one place.
  Date/Author: 2026-03-07 / Codex
- Decision: Return Rust-owned wrapper structs for publish warnings, deployment history, layout data, and environment metadata instead of exposing raw protobuf messages.
  Rationale: The plan goal is a typed Rust-native surface, and the generated protobuf module is not meant to be the user-facing API.
  Date/Author: 2026-03-07 / Codex
- Decision: Default `AppGetObjectsOptions.only_class_function` to `true`.
  Rationale: The protobuf comment says newer Modal clients send `true`, which better matches current product behavior and avoids placeholder object noise.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: app lifecycle and environment management were incomplete. Final state for this pass: the Rust crate now exposes typed app lifecycle and environment management helpers, the public exports and surface spec are aligned with that API, and the standard cargo quality gates passed after one corrective edit pass. The remaining future work is broader parity beyond this plan, not cleanup within this feature.

## Context and Orientation

The current client namespace lives in `crates/modal-rs/src/client.rs`, where `ModalClient::apps()` and `ModalClient::environments()` are constructed. `crates/modal-rs/src/app.rs` already defines `App`, `AppCreateOptions`, `AppLogsOptions`, and `AppService`. `crates/modal-rs/src/environment.rs` defines `EnvironmentInfo` and `EnvironmentService`. The protobuf definitions for the missing functionality live in `crates/modal-rs/src/api.proto`, especially `AppDeployRequest`, `AppPublishRequest`, `AppListRequest`, `AppSetTagsRequest`, `EnvironmentCreateRequest`, `EnvironmentGetOrCreateRequest`, and `EnvironmentUpdateRequest`.

In this repository, an “environment” is a named Modal control-plane scope such as `main` or `dev`. An “app lifecycle” method is any RPC that changes or inspects a deployed app after creation, not just `AppCreate`.

## Plan of Work

Extend `crates/modal-rs/src/app.rs` with typed result and option structs for app listing, publish/deploy inputs, tag/object access, and deployment history. Add service methods that wrap the corresponding `ModalClientClient` RPCs and return Rust-native structs rather than raw protobuf messages. Keep the existing `App` type lightweight and move administrative operations into `AppService` methods that accept either `&App` or explicit `app_id` values where the proto requires them.

Then extend `crates/modal-rs/src/environment.rs` to support create, get-or-create, update, and delete. Use additive option structs with `Default` to preserve forward compatibility. Re-export all new public types from `crates/modal-rs/src/lib.rs` and update the surface spec in `docs/product-specs/modal-rs-surface.md`.

## Concrete Steps

Run from repository root `/Users/mish/sandboxes/modal-rs`.

    rg -n 'AppDeploy|AppPublish|AppList|AppRollback|AppSetTags|EnvironmentCreate|EnvironmentUpdate' crates/modal-rs/src/api.proto
    sed -n '289,420p' crates/modal-rs/src/app.rs
    sed -n '1,140p' crates/modal-rs/src/environment.rs

Implement the new service methods and tests, then run:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release

Expected successful verification is zero formatting diffs, no clippy warnings, passing tests, and a successful release build.

## Validation and Acceptance

Acceptance is met when a user can do all of the following from the Rust SDK without reaching for raw generated protobufs:

- List apps in an environment.
- Publish or deploy an app with typed options.
- Stop or roll back an app deployment.
- Read and update app tags or object metadata.
- Create, update, list, get-or-create, and delete environments.

At minimum, unit tests must prove request construction for each new method and response-to-struct mapping for list/history operations. If live verification is added, gate it behind ignored tests because credentials are not guaranteed in CI.

## Idempotence and Recovery

All code changes are additive and safe to re-run. If a new app or environment method turns out to require a different request shape than expected, keep the existing public type names stable and revise the internal mapping code. If a live verification test is added and fails due to credentials, mark it `#[ignore]` and keep the offline unit tests as the mandatory gate.

## Artifacts and Notes

    Missing RPCs in scope:
    - AppDeploy, AppDeploymentHistory, AppGetLayout, AppGetObjects, AppList
    - AppPublish, AppRollback, AppSetObjects, AppGetTags, AppSetTags, AppStop
    - EnvironmentCreate, EnvironmentDelete, EnvironmentGetOrCreate, EnvironmentUpdate

    Files changed before verification:
    - crates/modal-rs/src/app.rs
    - crates/modal-rs/src/environment.rs
    - crates/modal-rs/src/lib.rs
    - docs/product-specs/modal-rs-surface.md

    Verification results:
    - cargo fmt --all
    - cargo clippy -p modal-rs -- -D warnings
    - cargo test -p modal-rs
    - cargo build -p modal-rs --release

## Interfaces and Dependencies

The implementation must remain within these files unless a narrower helper extraction becomes necessary:

- `crates/modal-rs/src/app.rs`
- `crates/modal-rs/src/environment.rs`
- `crates/modal-rs/src/client.rs`
- `crates/modal-rs/src/lib.rs`
- `docs/product-specs/modal-rs-surface.md`

Required public surfaces at completion include additive `AppService` methods and additive `EnvironmentService` methods, with typed option/result structs following the repository’s existing `Default`-driven pattern.

Change note: On 2026-03-07 this plan was moved from `todo` to `active`, the app/environment lifecycle APIs were implemented, and the document was updated to reflect the newer `only_class_function` default plus the generated `Option<String>` mapping for environment updates.
