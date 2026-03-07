# Python App Authoring Surface Benchmark

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this work lands, `modal-rs` will have a documented and intentionally designed answer for the large Python-only benchmark gap: app authoring, schedules, retries, scheduler placement, and web endpoint helpers. The first outcome is not necessarily full Python parity; it is a coherent Rust-native design that lets a user define or configure the equivalent concepts without copying Python decorator semantics blindly.

## Progress

- [x] (2026-03-07 12:09Z) Split Python-only app-authoring parity into its own design-and-implementation stream.
- [ ] Prototype a Rust-native app-authoring design for schedules, retries, and endpoint metadata.
- [ ] Decide which Python benchmark features belong in `modal-rs` versus a higher-level crate.
- [ ] Implement the first stable subset in `crates/modal-rs`.
- [ ] Add docs and tests proving the chosen surface.

## Surprises & Discoveries

- Observation: Python exports a broad app-authoring surface that goes beyond direct protobuf object wrappers.
  Evidence: `modal-labs/modal-client` `py/modal/__init__.py` exports `Cron`, `Period`, `Retries`, `SchedulerPlacement`, `asgi_app`, `fastapi_endpoint`, `web_endpoint`, `web_server`, `wsgi_app`, `batched`, and `concurrent`.
- Observation: The current Rust crate is shaped as a runtime-control SDK, not a code-packaging and decorator-style authoring SDK.
  Evidence: `crates/modal-rs/src/lib.rs` exports control-plane object wrappers only.
- Observation: Some Python concepts map to proto messages (`Schedule`, `SchedulerPlacement`, retry fields), while others are purely product-layer authoring helpers.
  Evidence: `crates/modal-rs/src/api.proto` includes schedule and placement messages but not Python decorator semantics.

## Decision Log

- Decision: Treat this plan as an architecture-and-prototype effort first, not a blind parity sprint.
  Rationale: Rust needs a native API shape for app definition; Python’s decorator model does not transfer directly.
  Date/Author: 2026-03-07 / Codex
- Decision: Do not block core proto/libmodal parity on this plan.
  Rationale: The benchmark gap is real, but it is broader and more product-architectural than the missing control-plane wrappers.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: the Rust crate has essentially none of the Python app-authoring surface. Completion means there is either a stable Rust-native implementation for a meaningful subset or a documented decision that some of this surface belongs outside `modal-rs`.

## Context and Orientation

The current public app-related Rust files are `crates/modal-rs/src/app.rs`, `function.rs`, `image.rs`, `sandbox.rs`, and `volume.rs`, but none of them define a higher-level authoring model. Python’s benchmark surface is spread across `py/modal/app.py`, `functions.py`, `partial_function.py`, `schedule.py`, `retries.py`, and `scheduler_placement.py`. The relevant proto data shapes for any eventual Rust implementation live in `crates/modal-rs/src/api.proto`, especially the schedule and placement messages.

In this plan, “app authoring” means defining workload metadata and behavior in code before deployment, not merely connecting to an already-deployed object. A “decorator” in Python is a function wrapper applied with `@name`; Rust will need a different mechanism.

## Plan of Work

Begin with a prototyping milestone. Write a short design note, likely as an ADR or a product-spec companion, that chooses a Rust-native representation for schedules, retries, placement, and endpoint metadata. Only after that design is testable should code changes land.

Implement the first stable subset where the proto mapping is clear and the Rust UX is defensible. Good candidates are pure data-shape concepts such as `Cron`, `Period`, `Retries`, or `SchedulerPlacement`. More invasive helpers such as ASGI or web endpoint packaging should be deferred until the crate has a coherent story for user code packaging and deployment.

## Concrete Steps

Run from repository root `/Users/mish/sandboxes/modal-rs`.

    rg -n 'message Schedule|message SchedulerPlacement|retry' crates/modal-rs/src/api.proto
    sed -n '1,220p' docs/product-specs/modal-rs-surface.md

Use Python only as a benchmark reference:

    wit rg 'Cron|Period|Retries|SchedulerPlacement|web_endpoint|fastapi_endpoint|wsgi_app|asgi_app|web_server|batched|concurrent' modal-labs/modal-client -g 'py/modal/__init__.py'

Before implementing code, create or update a design doc in `docs/` and record the decision in this plan. After any implementation:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release

## Validation and Acceptance

Acceptance for the first milestone is a clear documented Rust-native design plus at least one implemented, test-covered subset that maps cleanly from the proto surface. Acceptance for full completion is not “match every Python export”; it is “close the benchmark gap intentionally, with documented scope decisions and a coherent public Rust API.”

## Idempotence and Recovery

This plan explicitly allows prototyping. If the first design proves awkward, revise the design doc and this plan before writing more code. Do not commit to public Rust API names for decorator-like features until at least one prototype has been exercised and reviewed. Keep this plan’s `Decision Log` authoritative so a future agent can restart without repeating the same design debates.

## Artifacts and Notes

    Python benchmark-only families in scope:
    - schedules: Cron, Period
    - retries and scheduler placement
    - app/function authoring helpers
    - web endpoint/server/ASGI/WSGI/FastAPI helpers
    - batching and concurrency authoring helpers

## Interfaces and Dependencies

Expected touched areas:

- `docs/product-specs/`
- `crates/modal-rs/src/app.rs`
- `crates/modal-rs/src/function.rs`
- New Rust modules only after the design milestone proves the API shape
- `crates/modal-rs/src/lib.rs`

The first implementation milestone should prefer data-only types that map directly to protobuf messages before attempting higher-level authoring helpers.
