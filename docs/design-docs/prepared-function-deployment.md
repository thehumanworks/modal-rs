# Prepared Function Deployment

## Summary

`modal-rs` now has two distinct authoring layers:

1. typed authoring payloads that describe a prepared function artifact
2. a high-level deployment helper that turns that prepared artifact into a released function handle

This document defines the second layer. It keeps the crate focused on prepared artifacts that
already have an image ID and serialized function bytes, while still deferring automatic packaging
of local Rust code.

## Why This Exists

Before this change, the crate exposed the individual control-plane steps needed to deploy a
function, but not the workflow that ties them together. A caller had to understand and sequence:

- app lookup or creation
- `FunctionPrecreate`
- `FunctionCreate`
- app object registration or publish metadata wiring
- app publish or deploy
- function lookup by name

That left the crate with the raw pieces of authoring, but not a coherent deployment story.

## Chosen Public Shape

The prepared deployment API lives in `crates/modal-rs/src/function.rs` on `FunctionService`:

- `PreparedFunctionDeploymentSpec`
- `PreparedFunctionDeploymentResult`
- `PreparedFunctionReleaseMode`
- `PreparedFunctionReleaseResult`
- `FunctionService::deploy_prepared(...)`

This keeps the entry point alongside the existing function authoring and lookup APIs. `AppService`
remains the lower-level app lifecycle namespace underneath it.

## Deployment Inputs

`PreparedFunctionDeploymentSpec` is intentionally narrow. It requires:

- an app name
- a function tag, which is the object tag used for later lookup by name
- a prepared `FunctionDefinition`

It optionally accepts:

- an explicit environment name
- an `existing_function_id` for update flows
- release options via `PreparedFunctionReleaseMode`

The default release mode is publish-style release with the deployment name derived from the app
name and the app state defaulted to `Deployed`.

## Release Modes

Two release paths are supported because the underlying Modal APIs split them today.

### Publish mode

Publish mode uses `AppPublish`. The helper injects:

- `function_ids`: `function_tag -> created function_id`
- `definition_ids`: `created function_id -> definition_id`

The `definition_id` comes from `FunctionHandleInfo` returned by precreate/create. If Modal does not
return that metadata, the helper fails instead of silently publishing an incomplete mapping.

### Deploy mode

Deploy mode uses `AppSetObjects` followed by `AppDeploy`. The helper first indexes the newly
created function under the requested object tag, then runs `AppDeploy` with the caller's options.

This preserves the lower-level distinction that already exists in the control plane.

## Scope Boundary

This design is explicitly about deploying prepared artifacts. A prepared artifact means:

- the caller already has an image ID
- the caller already has `function_serialized` bytes in the format Modal expects

This design does not answer:

- how Rust source code becomes `function_serialized`
- how local Rust functions should be packaged
- whether a future Rust-native app builder should use macros, build scripts, or another mechanism

Those questions remain a separate packaging design problem.

## Testing Strategy

Offline tests stay in `crates/modal-rs/src/function.rs` and follow the existing crate pattern:
factor request planning into pure helpers and assert on the resulting typed requests/options.

Live validation uses an ignored integration test that:

- creates a temporary app name
- generates a prepared payload externally with local `python3 + cloudpickle`
- resolves an image ID through `agpy i id --codex`
- deploys through `deploy_prepared(...)`
- looks the function up by name and invokes it
- stops the temporary app in cleanup

Using Python for the fixture generation is acceptable here because the SDK surface being tested is
the prepared-artifact deployment path, not local packaging.
