# modal-rs SDK Function Authoring And Map Parity

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this plan lands, `modal-rs` should support the largest remaining Python-SDK parity gap that is still proto-feasible: creating function/class definitions from Rust (without raw protobuf usage) and executing multi-input map-style invocations (`map`, `starmap`, async map handles) on deployed functions.

A Rust user should be able to define an app-level function spec using typed builders, publish or update it through existing app APIs, and invoke it with unary or mapped inputs using typed result streams.

## Progress

- [x] (2026-03-09 12:55Z) Confirmed current Rust invocation supports unary `remote`/`spawn` but does not expose public map orchestration APIs.
- [x] (2026-03-09 12:55Z) Confirmed current protobuf includes `FunctionPrecreate`, `FunctionCreate`, `FunctionMap`, `FunctionPutInputs`, `FunctionFinishInputs`, `FunctionGetOutputs`, `MapAwait`, and `MapStartOrContinue`.
- [x] (2026-03-09 12:55Z) Confirmed Python map surface and implementation details from `py/modal/_functions.py` and `py/modal/parallel_map.py`.
- [ ] Design and land a typed Rust function-authoring surface over `FunctionPrecreate`/`FunctionCreate`/`ClassCreate`.
- [ ] Design and land typed Rust map orchestration APIs for `Function` and `FunctionCall`.
- [ ] Add deterministic unit tests for request construction, serialization format negotiation, and map result decoding.
- [ ] Add ignored live integration tests for function creation + unary invoke + mapped invoke + cleanup.
- [ ] Update `docs/product-specs/modal-rs-surface.md` and AGENTS durable notes for the new public API and explicitly deferred Python-only behavior.

## Surprises & Discoveries

- Observation: Rust already invokes deployed functions via `FunctionMap` with unary call type, so the transport and serialization paths needed for map are partially implemented.
  Evidence: `crates/modal-rs/src/function.rs` `invoke_unary` implementation.
- Observation: Raw map orchestration RPCs exist in the protocol but are intentionally unwrapped in the current Rust public surface.
  Evidence: `crates/modal-rs/src/api.proto` has `MapAwait`, `MapCheckInputs`, `MapStartOrContinue`; `docs/product-specs/modal-rs-surface.md` marks them out of scope today.
- Observation: Python `modal run` and related workflows depend on dynamic Python import/reference resolution and signature inspection, which cannot be replicated as a pure protobuf wrapper.
  Evidence: `modal-labs/modal-client` `py/modal/cli/import_refs.py` and `py/modal/cli/run.py`.
- Observation: Python map internals include retry queues and flow-control logic that are implementation details, not requirements for the Rust public API shape.
  Evidence: `py/modal/parallel_map.py` classes `InputPreprocessor`, `InputPumper`, and retry orchestration.
- Observation: Class/function definition parity requires a Rust-native authoring model, not Python decorator syntax, to remain maintainable.
  Evidence: Python authoring is decorator-centric in `py/modal/app.py`, while Rust currently exposes control-plane object wrappers.

## Decision Log

- Decision: Build a Rust-native typed authoring API instead of attempting Python decorator emulation.
  Rationale: Rust has no decorator model; typed builders are clearer and align with existing SDK style.
  Date/Author: 2026-03-09 / Codex
- Decision: Keep map parity focused on externally visible behavior (`map`, `starmap`, async map handles, ordered/unordered retrieval), not one-to-one internal algorithm parity with Python.
  Rationale: Python internals are optimized for its runtime model; Rust should implement stable behavior with idiomatic async streams.
  Date/Author: 2026-03-09 / Codex
- Decision: Explicitly defer Python runtime-reflection features (function-ref parsing from `.py::func`, dynamic CLI option synthesis from Python type hints) from this SDK plan.
  Rationale: Those are CLI/runtime concerns and not protobuf-surface responsibilities.
  Date/Author: 2026-03-09 / Codex
- Decision: Add map APIs as additive surfaces alongside existing unary `remote`/`spawn` behavior.
  Rationale: Preserve compatibility and reduce migration risk.
  Date/Author: 2026-03-09 / Codex

## Outcomes & Retrospective

Initial state: Rust has robust object and unary invocation wrappers, but no typed function-definition lifecycle and no public map orchestration equivalents.

Target state: Rust can author and publish function definitions through typed APIs and execute map-style workloads with typed result handling, while preserving current unary behavior and serialization guarantees.

Final retrospective should capture performance and backpressure behavior from live tests, plus any residual parity gaps intentionally deferred.

## Context and Orientation

Current Rust code:

    crates/modal-rs/src/function.rs
    crates/modal-rs/src/app.rs
    crates/modal-rs/src/authoring.rs
    crates/modal-rs/src/api.proto
    crates/modal-rs/src/lib.rs

Python parity references:

    modal-labs/modal-client
    - py/modal/app.py
    - py/modal/_functions.py
    - py/modal/parallel_map.py
    - py/modal/cli/run.py
    - py/modal/cli/import_refs.py

Terminology for this plan:

- “Authoring” means defining function/class metadata and dependencies before publication.
- “Map invocation” means a single function call context with multiple input items.
- “Unary invocation” means one input item (`remote`/`spawn`) and is already shipped.

## Plan of Work

Start with authoring type design. Add a new module (for example `crates/modal-rs/src/function_authoring.rs`) that defines typed builders for function/class definitions. These builders should capture image, mounts, volumes, secrets, schedule/retry/placement metadata, and runtime knobs already represented in protobuf. Wire this module into `lib.rs` exports.

Next, implement a service path in `FunctionService` (or an adjacent service) for precreate/create lifecycle using `FunctionPrecreate` and `FunctionCreate`. Keep generated protobuf types internal; the public API should only expose typed Rust structs and enums.

Then extend `Function` with map orchestration methods. Add additive APIs such as `map`, `starmap`, and `spawn_map` that return a typed handle/stream. Reuse existing serialization strategy (CBOR preferred, Pickle fallback) and blob promotion for oversized payloads.

After API shape is stable, add focused tests: request mapping, format negotiation, error mapping, ordered/unordered output retrieval, and cancellation behavior. Follow with ignored integration tests that create temporary app/function definitions, run unary and map calls, assert outputs, and clean up resources.

Finish by updating docs and AGENTS durable notes with the final exposed API and explicit deferrals.

## Concrete Steps

Run all commands from `/Users/mish/sandboxes/modal-rs`.

Research and interface inventory:

    rg -n "FunctionPrecreate|FunctionCreate|FunctionMap|FunctionPutInputs|FunctionFinishInputs|MapAwait|MapStartOrContinue|ClassCreate" crates/modal-rs/src/api.proto
    sed -n '1,340p' crates/modal-rs/src/function.rs
    wit sed -n '1,340p' modal-labs/modal-client py/modal/parallel_map.py
    wit rg -l 'FunctionPrecreate|FunctionCreate|MapAwait|MapStartOrContinue|map|starmap|spawn_map' modal-labs/modal-client

Implementation skeleton steps:

    rg -n "pub mod function|pub use function::" crates/modal-rs/src/lib.rs
    rg -n "struct FunctionService|impl FunctionService" crates/modal-rs/src/function.rs
    rg -n "mod tests" crates/modal-rs/src/function.rs

Suggested live integration test names to add:

    cargo test -p modal-rs function_unary_live_roundtrip -- --ignored --exact
    cargo test -p modal-rs function_map_live_roundtrip -- --ignored --exact
    cargo test -p modal-rs function_map_cancel_live_roundtrip -- --ignored --exact

Repository verification commands:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release

## Validation and Acceptance

Acceptance is met when:

- a typed Rust API exists for function/class definition lifecycle over create/precreate RPCs,
- map orchestration is publicly exposed as typed Rust APIs (not raw protobuf),
- unary invocation behavior remains backward compatible,
- unit tests cover serialization, request construction, and map output handling,
- at least one live ignored integration test verifies real map behavior and cleanup.

Final implementation reporting must include automated/manual validation mode, commands run, observed results, resources created, and cleanup results.

## Idempotence and Recovery

All new APIs must be additive. Do not remove existing `Function::remote`/`spawn` call paths during this plan.

If map API naming or iterator ergonomics proves unstable, keep internal implementation and rename public wrappers before merging rather than deleting transport logic.

Live tests must use timestamp-suffixed resource names and always run cleanup in `drop`/`finally` style paths. On cleanup failure, record resource IDs and cleanup attempts before retrying.

## Artifacts and Notes

Proto capability evidence:

    Present:
    - FunctionPrecreate
    - FunctionCreate
    - FunctionMap
    - FunctionPutInputs
    - FunctionFinishInputs
    - FunctionGetOutputs
    - MapAwait / MapCheckInputs / MapStartOrContinue

Current Rust gap evidence:

    Publicly available now:
    - Function::remote
    - Function::spawn
    - FunctionCall::poll/get/cancel

    Missing now:
    - typed function-definition lifecycle
    - typed map/starmap/spawn_map surface

Python-runtime boundary evidence:

    `py/modal/cli/import_refs.py` and `py/modal/cli/run.py` resolve `.py::symbol`
    references and inspect Python function signatures at runtime. This is out of scope
    for a pure protobuf wrapper and belongs to CLI/runtime integration work.

## Interfaces and Dependencies

Primary files expected to change:

- `crates/modal-rs/src/function.rs`
- `crates/modal-rs/src/lib.rs`
- new module(s) for typed authoring lifecycle (for example `crates/modal-rs/src/function_authoring.rs`)
- optionally `crates/modal-rs/src/app.rs` for publish/deploy linkage helpers
- `docs/product-specs/modal-rs-surface.md`
- `AGENTS.md` (`## modal-rs notes`) when new durable behavior is confirmed

Dependencies:

- No hard dependency on other new plans.
- This plan is a prerequisite for full CLI `run/deploy/serve` parity plan.

Explicit non-goals for this plan:

- Python decorator syntax parity (`@app.function`, framework decorators)
- Python module import/reflection behavior (`module.py::func`) in the SDK
- CLI-level argument synthesis from Python type hints

Change note (2026-03-09 / Codex): Created this new ExecPlan to close proto-feasible SDK parity gaps for function authoring lifecycle and map orchestration while explicitly deferring Python-runtime-only behaviors.
