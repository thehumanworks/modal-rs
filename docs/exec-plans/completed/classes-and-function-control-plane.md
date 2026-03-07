# Classes And Function Control Plane Parity

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this work lands, Rust users will be able to access deployed Modal classes (`Cls`) and the missing advanced function-control features that sit between simple invocation and full app authoring. They should be able to look up a class, create an instance, call instance methods as functions, inspect function stats, update scheduling parameters, and cover the remaining function-control RPCs with a documented public design.

## Progress

- [x] (2026-03-07 12:09Z) Recorded the current gap between `FunctionService` and the proto/go class-control surface.
- [x] (2026-03-07 16:23Z) Added `crates/modal-rs/src/cls.rs` with typed `Cls`, `ClsService`, `ClsInstance`, and class-parameter binding via `FunctionBindParams`.
- [x] (2026-03-07 16:23Z) Extended `crates/modal-rs/src/function.rs` with current-stats, scheduling-update, and call-graph helpers plus a class-method lookup guard on `FunctionService::from_name`.
- [x] (2026-03-07 16:23Z) Decided to keep raw `MapAwait`, `MapCheckInputs`, and `MapStartOrContinue` out of the public Rust surface for now and documented that decision below.
- [x] (2026-03-07 16:23Z) Added offline unit tests covering class parameter binding, bound method construction, function stats mapping, scheduling request mapping, and call-graph response mapping.
- [x] (2026-03-07 16:23Z) Updated public exports, product/docs surface snapshots, and AGENTS knowledge; ran `cargo fmt --all`, `cargo clippy -p modal-rs -- -D warnings`, `cargo test -p modal-rs`, and `cargo build -p modal-rs --release`.

## Surprises & Discoveries

- Observation: `modal-go` exposes class lookup, instance creation, method retrieval, function stats, and autoscaler updates.
  Evidence: `modal-labs/modal-client` `go/cls.go` and `go/function.go`.
- Observation: The current Rust `FunctionService` supports only `from_name`, and `Function` supports only unary `remote` and `spawn`.
  Evidence: `crates/modal-rs/src/function.rs`.
- Observation: The proto surface includes more than stats and autoscaler updates; it also includes bind-params, call graph, map orchestration, and several worker-oriented function RPCs.
  Evidence: `crates/modal-rs/src/api.proto` `Function*` and `Map*` RPCs.
- Observation: `ClassGet` already returns the class service function id plus enough method metadata to build method `Function` handles directly, so wildcard `FunctionGet` lookup is not required on the Rust side.
  Evidence: `crates/modal-rs/src/api.proto` `ClassGetResponse` / `ClassHandleMetadata`; implemented in `crates/modal-rs/src/cls.rs`.
- Observation: Prost generates enum variants using the full proto prefix (`ParamSerializationFormatProto`, `ParamTypeString`, etc.), so Rust-side validation should use those generated names or `as_str_name()`.
  Evidence: generated `target/debug/build/modal-rs-*/out/modal.client.rs` during `cargo clippy`.

## Decision Log

- Decision: Land `Cls` support and user-facing function control first, then decide whether worker-oriented RPCs deserve raw public exposure.
  Rationale: Class lookup and stats are clearly user-facing in Go; some other function RPCs are lower-level and may need a more careful Rust design.
  Date/Author: 2026-03-07 / Codex
- Decision: Keep Python-style decorators and app-definition helpers out of this plan.
  Rationale: Those are benchmark-only higher-level features and belong in the separate Python app-authoring plan.
  Date/Author: 2026-03-07 / Codex
- Decision: Use `ClassGet` as the public class lookup path and `FunctionBindParams` only as an implementation detail of `Cls::instance_with_parameters`.
  Rationale: `ClassGet` is the direct control-plane RPC for deployed classes and returns typed class/service metadata without relying on wildcard function naming conventions.
  Date/Author: 2026-03-07 / Codex
- Decision: Expose call-graph retrieval on `FunctionCall`, not `Function`.
  Rationale: `FunctionGetCallGraphRequest` keys off `function_call_id`, so the natural Rust home is the spawned/in-flight call handle rather than the deployment handle.
  Date/Author: 2026-03-07 / Codex
- Decision: Support only `PARAM_SERIALIZATION_FORMAT_PROTO` class binding and only the currently schema-backed scalar value types (`string`, `int`, `bytes`, `bool`).
  Rationale: The repo has enough local evidence to implement the proto path coherently, but not the legacy pickle-serialized class parameter path without introducing a weak or guessed API.
  Date/Author: 2026-03-07 / Codex
- Decision: Leave raw `MapAwait`, `MapCheckInputs`, and `MapStartOrContinue` unwrapped.
  Rationale: Those RPCs expose attempt tokens, last-entry cursors, and input-plane orchestration details that do not map cleanly onto the current `Function` / `FunctionCall` surface; documenting the deferral is clearer than shipping a low-level public API that likely needs redesign.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: the Rust SDK supported simple deployed-function lookup and invocation but not classes or function-control operations beyond cancellation and polling.

Completed state: Rust users can now look up deployed classes with `ModalClient::classes()` / `ModalClient::cls()`, instantiate them through `Cls::instance` or `Cls::instance_with_parameters`, and resolve bound methods into normal `Function` handles. `Function` now exposes typed current stats and scheduling/autoscaler updates, and `FunctionCall` exposes typed call-graph retrieval.

The main deliberate non-delivery is raw `Map*` exposure. That gap is now documented as an intentional future design task rather than an accidental omission.

## Context and Orientation

`crates/modal-rs/src/function.rs` already contains the main invocation path, handle metadata parsing, and `FunctionCall` polling logic. That file is the correct home for stats, autoscaler, and call-graph additions. A new `cls.rs` module should follow the same shape used by other object domains: a service namespace, an object wrapper, typed option structs, and tests. Relevant proto messages include `ClassGetRequest`, `FunctionBindParamsRequest`, `FunctionGetCallGraphRequest`, `FunctionGetCurrentStatsRequest`, `FunctionUpdateSchedulingParamsRequest`, and the `Map*` messages in `crates/modal-rs/src/api.proto`.

A “class” here means a deployed Modal class object whose methods are invoked through a class instance. A “control-plane” method means an API call that inspects or adjusts runtime scheduling behavior rather than running user code directly.

## Plan of Work

Add `crates/modal-rs/src/cls.rs` and expose `ModalClient::classes()` plus re-exports from `lib.rs`. The minimum public class model should mirror Go: look up a class by app/name, instantiate it with optional parameters, and retrieve bound methods as `Function` objects.

Then extend `function.rs` with typed accessors for current stats, scheduling updates, and call-graph retrieval. `FunctionBindParams` stays private behind the class instance API. `Map*` stays out of the exported surface and is recorded in `Decision Log` and docs as an intentional follow-up once the crate has a higher-level async-map abstraction.

## Concrete Steps

Run from repository root `/Users/mish/sandboxes/modal-rs`.

    rg -n 'ClassGet|FunctionBindParams|FunctionGetCallGraph|FunctionGetCurrentStats|FunctionUpdateSchedulingParams|MapAwait|MapStartOrContinue' crates/modal-rs/src/api.proto
    sed -n '1,260p' crates/modal-rs/src/function.rs

Use `modal-go` only as a parity check for the user-facing portions:

    curl -L --silent https://raw.githubusercontent.com/modal-labs/libmodal/main/modal-go/cls.go | sed -n '1,260p'
    curl -L --silent https://raw.githubusercontent.com/modal-labs/libmodal/main/modal-go/function.go | sed -n '320,395p'

After implementation:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release

## Validation and Acceptance

Acceptance is met when a Rust user can:

- Look up a deployed class by app and class name.
- Create an instance and resolve a method into a callable `Function`.
- Retrieve current function stats.
- Update function scheduling or autoscaler settings through typed parameters.
- Retrieve call-graph or other clearly user-facing function-control data if exposed.

Tests must cover class method binding and at least one advanced function-control request/response path.

## Idempotence and Recovery

This plan is safe to execute incrementally. The code changes are additive and local to `modal-rs`. Re-running the test/build commands is safe. If a future pass adds async-map support, it should build on the documented `Map*` deferral rather than retrofitting the typed `Cls` or `FunctionCall` APIs added here.

## Artifacts and Notes

    Implemented Rust surface:
    - `crates/modal-rs/src/cls.rs` provides `ClsService::from_name`, `Cls::instance`, `Cls::instance_with_parameters`, and `ClsInstance::method`
    - `crates/modal-rs/src/function.rs` provides `Function::current_stats`, `Function::update_scheduling_params`, and `FunctionCall::call_graph`
    - `crates/modal-rs/src/client.rs` adds `ModalClient::classes()` and `ModalClient::cls()`
    - `crates/modal-rs/src/lib.rs` re-exports the new class/function-control types

    Verification transcripts:
    - `cargo clippy -p modal-rs -- -D warnings` -> `Finished 'dev' profile ...`
    - `cargo test -p modal-rs` -> `128 passed; 0 failed` plus `6` passing doc tests
    - `cargo build -p modal-rs --release` -> `Finished 'release' profile ...`

## Interfaces and Dependencies

Expected files and surfaces:

- `crates/modal-rs/src/cls.rs`
- `crates/modal-rs/src/function.rs`
- `crates/modal-rs/src/client.rs`
- `crates/modal-rs/src/lib.rs`
- `docs/product-specs/modal-rs-surface.md`

The public Rust surface now includes:

- `ModalClient::classes()` and `ModalClient::cls()`
- `ClsService::from_name(app_name, class_name, ClsFromNameOptions) -> Result<Cls>`
- `Cls::instance(&mut ModalClient) -> Result<ClsInstance>`
- `Cls::instance_with_parameters(&mut ModalClient, BTreeMap<String, ClsParameterValue>) -> Result<ClsInstance>`
- `ClsInstance::method(name) -> Result<Function>`
- `Function::current_stats(&mut ModalClient) -> Result<FunctionCurrentStats>`
- `Function::update_scheduling_params(&mut ModalClient, FunctionSchedulingParams) -> Result<()>`
- `FunctionCall::call_graph(&mut ModalClient) -> Result<FunctionCallGraph>`

`FunctionBindParams` and raw `Map*` RPCs remain internal/unwrapped by design.

Change note: Updated this ExecPlan to reflect the completed class/function-control implementation, the explicit `Map*` deferral, and the passing verification commands.
