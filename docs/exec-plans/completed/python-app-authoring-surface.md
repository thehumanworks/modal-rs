# Python App Authoring Surface Benchmark

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

This plan is resolved by documenting that Python-style app authoring remains outside the current `modal-rs` crate scope. A maintainer should be able to inspect the exported Rust surface, the completed tracker, and this plan and see that the crate is still a control-plane/runtime SDK rather than a Rust-native decorator or packaging framework.

## Progress

- [x] (2026-03-07 12:09Z) Split Python-only app-authoring parity into its own design-and-implementation stream.
- [x] (2026-03-07 18:29Z) Audited the current Rust export surface and the existing `docs/` tree for a Rust-native app-authoring design or implementation.
- [x] (2026-03-07 18:29Z) Confirmed that the crate still exports runtime/control-plane wrappers only and that no design doc or implementation for schedules/retries/endpoint authoring exists in the repository.
- [x] (2026-03-07 18:29Z) Closed this plan without implementation and recorded the out-of-scope rationale here and in the umbrella tracker.

## Surprises & Discoveries

- Observation: Python exports a broad app-authoring surface that goes beyond direct protobuf object wrappers.
  Evidence: `modal-labs/modal-client` `py/modal/__init__.py` exports `Cron`, `Period`, `Retries`, `SchedulerPlacement`, `asgi_app`, `fastapi_endpoint`, `web_endpoint`, `web_server`, `wsgi_app`, `batched`, and `concurrent`.
- Observation: The current Rust crate is shaped as a runtime-control SDK, not a code-packaging and decorator-style authoring SDK.
  Evidence: `crates/modal-rs/src/lib.rs` exports control-plane object wrappers only.
- Observation: Some Python concepts map to proto messages (`Schedule`, `SchedulerPlacement`, retry fields), while others are purely product-layer authoring helpers.
  Evidence: `crates/modal-rs/src/api.proto` includes schedule and placement messages but not Python decorator semantics.
- Observation: The repository still contains no design doc, ADR, or implementation module that chooses a Rust-native public API for app authoring.
  Evidence: `docs/design-docs/`, `docs/product-specs/`, and `crates/modal-rs/src/` contain no schedule/retries/endpoint authoring surface beyond the parity-plan notes.

## Decision Log

- Decision: Treat this plan as an architecture-and-prototype effort first, not a blind parity sprint.
  Rationale: Rust needs a native API shape for app definition; Python’s decorator model does not transfer directly.
  Date/Author: 2026-03-07 / Codex
- Decision: Do not block core proto/libmodal parity on this plan.
  Rationale: The benchmark gap is real, but it is broader and more product-architectural than the missing control-plane wrappers.
  Date/Author: 2026-03-07 / Codex
- Decision: Close this plan without implementation for the current `modal-rs` crate.
  Rationale: The current repository still presents `modal-rs` as a control-plane/runtime SDK, and there is no in-repo design artifact establishing a Rust-native app-authoring API. Recording that scope boundary is more truthful than leaving an implied near-term build task in `todo`.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: the Rust crate had essentially none of the Python app-authoring surface.

Closed state: that remains true, and the repository still does not define a Rust-native replacement design. This plan now records that Python-style app authoring is outside the current shipped scope of `modal-rs`; future work should begin with a dedicated design artifact or a separate higher-level crate decision.

## Context and Orientation

The current public app-related Rust files are `crates/modal-rs/src/app.rs`, `function.rs`, `image.rs`, `sandbox.rs`, `volume.rs`, and the other control-plane wrappers exported by `crates/modal-rs/src/lib.rs`. None of them define a higher-level authoring model. The relevant proto data shapes for any eventual Rust implementation live in `crates/modal-rs/src/api.proto`, especially the schedule and placement messages, but those data shapes are not currently wrapped as standalone user-facing authoring types.

In this plan, “app authoring” means defining workload metadata and behavior in code before deployment, not merely connecting to an already-deployed object. A “decorator” in Python is a function wrapper applied with `@name`; Rust will need a different mechanism.

## Plan of Work

No source or design-doc changes are taken in this closure pass. The work here is to verify that the repository still lacks a Rust-native app-authoring design, record that the feature family remains out of scope for the current crate, and move the plan into `docs/exec-plans/completed/` with that rationale intact.

## Concrete Steps

Run from repository root `/Users/mish/.codex/worktrees/158a/modal-rs`.

    rg -n 'message Schedule|message SchedulerPlacement|retry' crates/modal-rs/src/api.proto
    sed -n '1,220p' docs/product-specs/modal-rs-surface.md
    rg -n 'Cron|Period|Retries|SchedulerPlacement|web_endpoint|fastapi_endpoint|wsgi_app|asgi_app|web_server|batched|concurrent' docs/product-specs docs/design-docs crates/modal-rs/src

No cargo quality gates are required in this closure pass because no Rust source changed.

## Validation and Acceptance

Acceptance for this closure pass is met when:

- Repo inspection shows the proto contains schedule/placement data shapes.
- Repo inspection shows the current Rust crate and docs still lack a Rust-native app-authoring design or implementation.
- This plan and the umbrella tracker record that scope decision explicitly.

## Idempotence and Recovery

The verification commands are read-only and safe to re-run. If future work begins, start with a design note or ADR, then reopen or supersede this plan so the repository history still explains why the first parity pass deferred the feature family.

## Artifacts and Notes

    2026-03-07 18:29Z verification snapshot:
    - `api.proto` still contains schedule and scheduler-placement messages.
    - `docs/` contains no Rust-native app-authoring design artifact.
    - `crates/modal-rs/src/lib.rs` still exports control-plane/runtime wrappers only.

## Interfaces and Dependencies

Current verified state:

- `crates/modal-rs/src/lib.rs` exports the current control-plane/runtime SDK surface only.
- No standalone Rust authoring types such as `Cron`, `Period`, `Retries`, or `SchedulerPlacement` are publicly exposed.
- No Rust-native endpoint/server/ASGI/WSGI/FastAPI authoring helpers exist in the crate.

Change note (2026-03-07 / Codex): closed this plan without implementation after verifying that Python-style app authoring remains outside the current shipped scope of `modal-rs`.
