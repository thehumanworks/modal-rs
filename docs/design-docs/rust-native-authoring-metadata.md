# Rust-Native Authoring Metadata

## Summary

`modal-rs` should treat Python app authoring as two separate problems:

1. stable, proto-backed workload metadata that already exists in `api.proto`
2. higher-level function/web authoring helpers that require packaging user code and framework adapters

This document chooses the first category as the stable `modal-rs` scope for now. The initial Rust-native surface is a set of typed metadata values for schedules, retry policy, and scheduler placement. These types are public, testable, and intentionally independent from any decorator-style app builder.

## Why This Exists

The Python SDK exposes `Cron`, `Period`, `Retries`, `SchedulerPlacement`, and decorator helpers such as `web_endpoint`, `fastapi_endpoint`, `asgi_app`, and `wsgi_app`. In Rust, the current crate is a control-plane and deployed-object SDK. It can create apps, look up functions, publish objects, and update runtime settings, but it does not yet define new functions from Rust source code.

Blindly mirroring Python decorators would produce an unstable API, because Rust does not have a direct equivalent to Python's `@app.function(...)` authoring flow and the crate does not yet own a code-packaging model. The proto already gives us a better seam: schedule, retry, and placement are standalone data shapes that can later plug into a future app/function builder.

## Chosen Public Shape

The initial public authoring surface lives in a dedicated module and exports:

- `Schedule`: enum for a scheduled trigger
- `Cron`: cron expression + optional timezone
- `Period`: calendar/interval schedule components
- `Retries`: retry-policy metadata using `std::time::Duration`
- `SchedulerPlacement`: stable placement metadata using non-deprecated proto fields

These types are value objects. They validate their own contents and can convert to the internal protobuf messages used by future authoring APIs.

## Scope Boundaries

Included in `modal-rs` now:

- `Schedule` mapped from `api.proto` `Schedule`
- `Retries` mapped from `api.proto` `FunctionRetryPolicy`
- `SchedulerPlacement` mapped from `api.proto` `SchedulerPlacement.regions` and `SchedulerPlacement.nonpreemptible`

Explicitly not included yet:

- `App::function` or any decorator-style authoring API
- ASGI / WSGI / FastAPI / generic web endpoint helpers
- batching and concurrency decorators
- Python's `SchedulerPlacement` fields backed by deprecated proto members (`_zone`, `_lifecycle`, `_instance_types`)

Those features require a broader packaging and deployment story. They should land only after `modal-rs` has a coherent Rust-native function-definition model, potentially in a higher-level crate if framework integration becomes the main concern.

## Rust-Native Decisions

### `Retries` uses `Duration`

The proto stores retry delays in milliseconds. The Rust API should expose `std::time::Duration` instead of raw millisecond integers. This keeps the public surface idiomatic while still converting losslessly into the protobuf fields.

### `Cron` keeps timezone optional

Python defaults cron schedules to `"UTC"`. The Rust value keeps timezone optional so the public API does not silently bake in policy defaults. Callers who want Python-equivalent behavior can set `"UTC"` explicitly.

### `SchedulerPlacement` only exposes stable fields

The proto comment and field names mark `_zone`, `_lifecycle`, and `_instance_types` as deprecated. Python's current helper still accepts values that populate those deprecated fields because it is labeled experimental. `modal-rs` should not freeze those deprecated fields into a stable public Rust API. The stable Rust surface exposes only:

- `regions`
- `nonpreemptible`

This gives Rust users a defensible placement API without inheriting Python's deprecated or experimental knobs.

## Validation Rules

The new metadata layer should validate what is directly evidenced by the current proto shape and upstream client behavior:

- `Cron` requires a non-empty cron string and, when provided, a non-empty timezone.
- `Period` requires at least one non-zero component.
- `Retries` requires:
  - non-negative retry counts
  - `backoff_coefficient` between `1.0` and `10.0`
  - `initial_delay` at most `60s`
  - `max_delay` between `1s` and `60s`
  - retry delays that convert exactly to whole milliseconds
- `SchedulerPlacement` rejects blank region strings.

The retry bounds come from the current Python client validation and should be documented as product constraints until the backend proves otherwise.

## Layer Placement

This metadata module belongs in the ergonomic layer, alongside other typed wrappers such as `CloudBucketMount`. It is not yet a service namespace because it does not issue RPCs on its own.

Future builder-style APIs should depend on this metadata layer rather than redefining schedule/retry/placement structs.

## Follow-On Work

The next shipped authoring milestone after this metadata layer is the prepared-artifact deployment
flow documented in `prepared-function-deployment.md`. That work composes existing app/function RPCs
once a caller already has a prepared artifact.

The remaining packaging milestone, if pursued, should define how Rust code becomes a Modal function
or app object at all. That design must answer:

- how a Rust function is identified and packaged
- how authored functions attach images, secrets, mounts, and metadata
- whether web/framework helpers belong in `modal-rs` or in framework-specific/higher-level crates

Until that exists, `modal-rs` should limit itself to reusable authoring metadata and explicit scope documentation.
