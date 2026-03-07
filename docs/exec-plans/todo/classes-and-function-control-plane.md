# Classes And Function Control Plane Parity

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this work lands, Rust users will be able to access deployed Modal classes (`Cls`) and the missing advanced function-control features that sit between simple invocation and full app authoring. They should be able to look up a class, create an instance, call instance methods as functions, inspect function stats, update scheduling parameters, and cover the remaining function-control RPCs with a documented public design.

## Progress

- [x] (2026-03-07 12:09Z) Recorded the current gap between `FunctionService` and the proto/go class-control surface.
- [ ] Add a new `cls.rs` module with `Cls`, `ClsService`, and `ClsInstance`.
- [ ] Extend `crates/modal-rs/src/function.rs` with advanced function-control methods.
- [ ] Decide how map-orchestration RPCs (`MapAwait`, `MapCheckInputs`, `MapStartOrContinue`) should surface in Rust.
- [ ] Add tests for class lookup, method binding, and function-control request mapping.
- [ ] Update public exports and product surface docs.

## Surprises & Discoveries

- Observation: `modal-go` exposes class lookup, instance creation, method retrieval, function stats, and autoscaler updates.
  Evidence: `modal-labs/modal-client` `go/cls.go` and `go/function.go`.
- Observation: The current Rust `FunctionService` supports only `from_name`, and `Function` supports only unary `remote` and `spawn`.
  Evidence: `crates/modal-rs/src/function.rs`.
- Observation: The proto surface includes more than stats and autoscaler updates; it also includes bind-params, call graph, map orchestration, and several worker-oriented function RPCs.
  Evidence: `crates/modal-rs/src/api.proto` `Function*` and `Map*` RPCs.

## Decision Log

- Decision: Land `Cls` support and user-facing function control first, then decide whether worker-oriented RPCs deserve raw public exposure.
  Rationale: Class lookup and stats are clearly user-facing in Go; some other function RPCs are lower-level and may need a more careful Rust design.
  Date/Author: 2026-03-07 / Codex
- Decision: Keep Python-style decorators and app-definition helpers out of this plan.
  Rationale: Those are benchmark-only higher-level features and belong in the separate Python app-authoring plan.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: the Rust SDK supports simple deployed-function lookup and invocation but not classes or function-control operations beyond cancellation and polling. Completion means deployed classes and advanced function administration are available in a typed, documented Rust API.

## Context and Orientation

`crates/modal-rs/src/function.rs` already contains the main invocation path, handle metadata parsing, and `FunctionCall` polling logic. That file is the correct home for stats, autoscaler, and call-graph additions. A new `cls.rs` module should follow the same shape used by other object domains: a service namespace, an object wrapper, typed option structs, and tests. Relevant proto messages include `ClassGetRequest`, `FunctionBindParamsRequest`, `FunctionGetCallGraphRequest`, `FunctionGetCurrentStatsRequest`, `FunctionUpdateSchedulingParamsRequest`, and the `Map*` messages in `crates/modal-rs/src/api.proto`.

A “class” here means a deployed Modal class object whose methods are invoked through a class instance. A “control-plane” method means an API call that inspects or adjusts runtime scheduling behavior rather than running user code directly.

## Plan of Work

Add `crates/modal-rs/src/cls.rs` and expose `ModalClient::classes()` plus re-exports from `lib.rs`. The minimum public class model should mirror Go: look up a class by app/name, instantiate it with optional parameters, and retrieve bound methods as `Function` objects.

Then extend `function.rs` with typed accessors for current stats, scheduling updates, and call-graph retrieval. For `FunctionBindParams` and `Map*` RPCs, write a short design note in `Decision Log` after validating how they fit into the current `Function` and `FunctionCall` objects; if a stable Rust API is not yet obvious, land the clearly user-facing pieces first and leave explicit TODOs in the plan rather than forcing an incoherent surface.

## Concrete Steps

Run from repository root `/Users/mish/sandboxes/modal-rs`.

    rg -n 'ClassGet|FunctionBindParams|FunctionGetCallGraph|FunctionGetCurrentStats|FunctionUpdateSchedulingParams|MapAwait|MapStartOrContinue' crates/modal-rs/src/api.proto
    sed -n '1,260p' crates/modal-rs/src/function.rs

Use `modal-go` only as a parity check for the user-facing portions:

    wit rg '^func \\([^)]+\\) [A-Z][A-Za-z0-9_]+' modal-labs/modal-client -g 'go/cls.go'
    wit rg '^func \\([^)]+\\) [A-Z][A-Za-z0-9_]+' modal-labs/modal-client -g 'go/function.go'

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

This plan is safe to execute incrementally. If map orchestration or param binding turns out to need a larger API redesign, do not block class support and stats on that uncertainty. Record the unresolved surface in `Decision Log`, ship the stable pieces, and leave the remaining unchecked items in `Progress`.

## Artifacts and Notes

    Current Rust surface in scope:
    - Function lookup and unary invoke/spawn exist
    - Missing: Cls, class instance methods, stats, scheduling updates, call graph, map orchestration design

## Interfaces and Dependencies

Expected files and surfaces:

- `crates/modal-rs/src/cls.rs`
- `crates/modal-rs/src/function.rs`
- `crates/modal-rs/src/client.rs`
- `crates/modal-rs/src/lib.rs`
- `docs/product-specs/modal-rs-surface.md`

At completion, the public Rust surface should include a class namespace and additive methods on `Function` or `FunctionService` for the chosen user-facing control-plane operations.
