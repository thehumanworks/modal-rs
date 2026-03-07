# Python App Authoring Surface Benchmark

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this work lands, `modal-rs` will have a documented and intentionally designed answer for the large Python-only benchmark gap: app authoring, schedules, retries, scheduler placement, and web endpoint helpers. The first outcome is not necessarily full Python parity; it is a coherent Rust-native design that lets a user define or configure the equivalent concepts without copying Python decorator semantics blindly.

## Progress

- [x] (2026-03-07 12:09Z) Split Python-only app-authoring parity into its own design-and-implementation stream.
- [x] (2026-03-07 18:30Z) Read the plan, current Rust surfaces, proto definitions, and relevant docs; moved this plan from `todo` to `active`.
- [x] (2026-03-07 18:30Z) Chose a Rust-native design centered on proto-backed authoring metadata (`Schedule`, `Retries`, `SchedulerPlacement`) instead of decorator parity.
- [x] (2026-03-07 18:30Z) Decided which Python benchmark features belong in `modal-rs` versus a higher-level crate.
- [x] (2026-03-07 18:38Z) Implemented the first stable subset in `crates/modal-rs` as the new `authoring.rs` metadata module and exported it from `lib.rs`.
- [x] (2026-03-07 18:38Z) Added unit tests, a design doc, surface/architecture updates, and AGENTS durable notes.
- [x] (2026-03-07 18:38Z) Ran `cargo fmt --all`, `cargo clippy -p modal-rs -- -D warnings`, `cargo test -p modal-rs`, and `cargo build -p modal-rs --release` successfully.

## Surprises & Discoveries

- Observation: Python exports a broad app-authoring surface that goes beyond direct protobuf object wrappers.
  Evidence: `modal-labs/modal-client` `py/modal/__init__.py` exports `Cron`, `Period`, `Retries`, `SchedulerPlacement`, `asgi_app`, `fastapi_endpoint`, `web_endpoint`, `web_server`, `wsgi_app`, `batched`, and `concurrent`.
- Observation: The current Rust crate is shaped as a runtime-control SDK, not a code-packaging and decorator-style authoring SDK.
  Evidence: `crates/modal-rs/src/lib.rs` exports control-plane object wrappers only.
- Observation: Some Python concepts map to proto messages (`Schedule`, `SchedulerPlacement`, retry fields), while others are purely product-layer authoring helpers.
  Evidence: `crates/modal-rs/src/api.proto` includes schedule and placement messages but not Python decorator semantics.
- Observation: Python's current `SchedulerPlacement` helper is explicitly experimental and still writes deprecated proto fields (`_zone`, `_lifecycle`, `_instance_types`).
  Evidence: upstream `py/modal/scheduler_placement.py` builds `api_pb2.SchedulerPlacement` with deprecated members, while `crates/modal-rs/src/api.proto` only leaves `regions` and `nonpreemptible` as stable non-deprecated fields.
- Observation: Python validates retry policies with product-facing bounds that are not obvious from the proto alone.
  Evidence: upstream `py/modal/retries.py` constrains `backoff_coefficient` to `1.0..=10.0`, `initial_delay` to `0..=60s`, and `max_delay` to `1..=60s`.

## Decision Log

- Decision: Treat this plan as an architecture-and-prototype effort first, not a blind parity sprint.
  Rationale: Rust needs a native API shape for app definition; Python’s decorator model does not transfer directly.
  Date/Author: 2026-03-07 / Codex
- Decision: Do not block core proto/libmodal parity on this plan.
  Rationale: The benchmark gap is real, but it is broader and more product-architectural than the missing control-plane wrappers.
  Date/Author: 2026-03-07 / Codex
- Decision: The first stable subset will be reusable authoring metadata types, not a Rust equivalent of Python decorators.
  Rationale: `Schedule`, `FunctionRetryPolicy`, and `SchedulerPlacement` already exist as standalone proto shapes; Rust does not yet have a stable code-packaging or function-definition model.
  Date/Author: 2026-03-07 / Codex
- Decision: Expose only stable scheduler-placement fields in Rust and defer Python's experimental zone/instance-type/spot knobs.
  Rationale: the corresponding proto members are deprecated, so freezing them into a new stable Rust API would create avoidable compatibility debt.
  Date/Author: 2026-03-07 / Codex
- Decision: Use `std::time::Duration` in the Rust retry API instead of raw millisecond integers.
  Rationale: it is the natural Rust representation while still mapping cleanly to `FunctionRetryPolicy`.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: the Rust crate had essentially none of the Python app-authoring surface. Final state: `modal-rs` now has a coherent first answer for the gap. The crate exports typed `Schedule`, `Cron`, `Period`, `Retries`, and `SchedulerPlacement` values, backed by proto conversion and offline tests, while docs explicitly defer decorator/web/framework helpers until there is a Rust-native function-definition story.

What remains is intentionally larger than this plan: any future `App.function`-style Rust API, code packaging, and web endpoint/framework helpers. Those are now documented as follow-on design work instead of an ambiguous parity hole.

## Context and Orientation

The current public app-related Rust files are `crates/modal-rs/src/app.rs`, `function.rs`, `image.rs`, `sandbox.rs`, and `volume.rs`, but none of them define a higher-level authoring model. Python’s benchmark surface is spread across `py/modal/app.py`, `functions.py`, `partial_function.py`, `schedule.py`, `retries.py`, and `scheduler_placement.py`. The relevant proto data shapes for any eventual Rust implementation live in `crates/modal-rs/src/api.proto`, especially `Schedule`, `FunctionRetryPolicy`, and `SchedulerPlacement`.

In this plan, “app authoring” means defining workload metadata and behavior in code before deployment, not merely connecting to an already-deployed object. A “decorator” in Python is a function wrapper applied with `@name`; Rust will need a different mechanism.

The chosen doc for the Rust-native decision is `docs/design-docs/rust-native-authoring-metadata.md`. That document is the source of truth for which benchmark features belong in `modal-rs` now and which are deferred.

## Plan of Work

Begin with a design milestone. Write a short design note that chooses a Rust-native representation for schedules, retries, and placement, and explicitly defers endpoint/framework helpers. Only after that design is testable should code changes land.

Implement the first stable subset where the proto mapping is clear and the Rust UX is defensible. The target subset is a new typed metadata module exporting `Schedule`, `Cron`, `Period`, `Retries`, and `SchedulerPlacement`, with validation plus internal proto conversion helpers. More invasive helpers such as ASGI or web endpoint packaging should remain deferred until the crate has a coherent story for user code packaging and deployment.

## Concrete Steps

Run from repository root `/Users/mish/.codex/worktrees/3cf8/modal-rs`.

    rg -n 'message Schedule|message SchedulerPlacement|retry' crates/modal-rs/src/api.proto
    sed -n '1,220p' docs/product-specs/modal-rs-surface.md

Use Python only as a benchmark reference:

    curl -L --fail https://raw.githubusercontent.com/modal-labs/modal-client/main/py/modal/__init__.py | sed -n '1,220p'
    curl -L --fail https://raw.githubusercontent.com/modal-labs/modal-client/main/py/modal/retries.py | sed -n '1,220p'
    curl -L --fail https://raw.githubusercontent.com/modal-labs/modal-client/main/py/modal/schedule.py | sed -n '1,220p'
    curl -L --fail https://raw.githubusercontent.com/modal-labs/modal-client/main/py/modal/scheduler_placement.py | sed -n '1,220p'

Before implementing code, create or update a design doc in `docs/` and record the decision in this plan. After any implementation:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release

## Validation and Acceptance

Acceptance for the first milestone is a clear documented Rust-native design plus at least one implemented, test-covered subset that maps cleanly from the proto surface. Acceptance for full completion is not “match every Python export”; it is “close the benchmark gap intentionally, with documented scope decisions and a coherent public Rust API.” The chosen subset will be complete when users can construct schedule, retry, and stable scheduler-placement metadata in Rust without touching generated protobuf types.

## Idempotence and Recovery

This plan explicitly allows prototyping. If the first design proves awkward, revise the design doc and this plan before writing more code. Do not commit to public Rust API names for decorator-like features until at least one prototype has been exercised and reviewed. Keep this plan’s `Decision Log` authoritative so a future agent can restart without repeating the same design debates. Re-running the upstream `curl` commands is safe and should be preferred over relying on memory about Python behavior.

## Artifacts and Notes

    Python benchmark-only families in scope:
    - schedules: Cron, Period
    - retries and scheduler placement
    - app/function authoring helpers
    - web endpoint/server/ASGI/WSGI/FastAPI helpers
    - batching and concurrency authoring helpers

    2026-03-07 evidence gathered before implementation:
    - `api.proto` defines `FunctionRetryPolicy` at line 2031 and `Schedule` / `SchedulerPlacement` at lines 3042-3069.
    - Python exports benchmark symbols from `py/modal/__init__.py`, but web helpers live in `partial_function.py`, not in proto-backed value objects.
    - Python `SchedulerPlacement` currently writes deprecated proto fields, so the Rust stable subset should stay narrower.

    2026-03-07 implementation artifacts:
    - Added `crates/modal-rs/src/authoring.rs` with typed authoring metadata and 8 unit tests.
    - Added `docs/design-docs/rust-native-authoring-metadata.md` as the source-of-truth scope decision.
    - Updated `docs/product-specs/modal-rs-surface.md`, `docs/architecture/ARCHITECTURE.md`, and AGENTS durable notes.

    2026-03-07 verification transcripts:
    - `cargo fmt --all` -> success
    - `cargo clippy -p modal-rs -- -D warnings` -> success
    - `cargo test -p modal-rs` -> success (`152` unit tests + `6` doc tests)
    - `cargo build -p modal-rs --release` -> success

## Interfaces and Dependencies

Expected touched areas:

- `docs/product-specs/`
- `docs/design-docs/`
- `crates/modal-rs/src/app.rs`
- `crates/modal-rs/src/function.rs`
- New Rust authoring metadata module after the design milestone proves the API shape
- `crates/modal-rs/src/lib.rs`

The first implementation milestone should prefer data-only types that map directly to protobuf messages before attempting higher-level authoring helpers.

Change note: updated first for the research/design decision, then at completion to record the shipped `authoring.rs` subset, verification results, and the explicit deferral of decorator/web helper APIs.
