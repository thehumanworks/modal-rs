# modal-rs Prepared Remote Function Deployment

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.agents/skills/exec-plan/references/PLANS.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this work lands, a Rust user will be able to deploy a remote function from `modal-rs` end to end when they already have a prepared function artifact: a function definition, an image ID, and the serialized function payload required by Modal’s control plane. Instead of manually sequencing app creation, function precreate/create, object registration, and app publish/deploy calls, they will use one coherent Rust-native deployment flow that returns a deployed `Function` handle they can immediately call with `remote()` or `spawn()`.

This plan is intentionally narrower than “full Rust-native local code packaging”. It does not promise Python-style `@app.function`, proc-macro capture of Rust functions, or automatic local-binary packaging. The first stable subset is a deployment pipeline for prepared artifacts. That is the smallest defensible feature that turns the SDK’s existing low-level authoring pieces into a usable remote-function deployment story.

Success is visible when a user can write one Rust program that:

    1. connects to Modal,
    2. builds or resolves an image,
    3. supplies a prepared `FunctionDefinition`,
    4. deploys that function into an app and publishes it,
    5. looks the function up by name,
    6. invokes it successfully.

## Progress

- [x] (2026-03-10 14:10Z) Confirmed the SDK already wraps `FunctionPrecreate`, `FunctionCreate`, and `ClassCreate` via typed builders in `crates/modal-rs/src/function_authoring.rs`.
- [x] (2026-03-10 14:10Z) Confirmed the SDK already wraps app lifecycle publish/deploy/object-tag operations in `crates/modal-rs/src/app.rs`.
- [x] (2026-03-10 14:10Z) Confirmed the SDK still lacks a cohesive deployment pipeline and a Rust-native packaging story; current create APIs are too low-level for end-to-end remote-function deployment.
- [x] (2026-03-10 14:10Z) Reviewed prior design conclusions in `docs/design-docs/rust-native-authoring-metadata.md` and the shipped authoring plan in `docs/exec-plans/todo/modalrs-sdk-function-authoring-and-map-parity.md`.
- [x] (2026-03-10 14:35Z) Added `docs/design-docs/prepared-function-deployment.md` and updated design/architecture/spec indexes to document the prepared-artifact deployment boundary.
- [x] (2026-03-10 15:05Z) Implemented `FunctionService::deploy_prepared(...)` with `PreparedFunctionDeploymentSpec`, `PreparedFunctionDeploymentResult`, `PreparedFunctionReleaseMode`, and `PreparedFunctionReleaseResult`.
- [x] (2026-03-10 15:20Z) Added deterministic offline tests for release planning, object tagging, definition-id validation, and default authoring-format behavior.
- [x] (2026-03-10 16:05Z) Added ignored live coverage in `crates/modal-rs/tests/function_live.rs` and validated deploy-by-name then invoke against Modal with cleanup using a Python 3.13 image fixture.
- [x] (2026-03-10 16:10Z) Updated `docs/product-specs/modal-rs-surface.md`, `docs/product-specs/index.md`, `docs/design-docs/rust-native-authoring-metadata.md`, `docs/architecture/ARCHITECTURE.md`, `AGENTS.md`, and `crates/modal-rs/AGENTS.md` for the new public surface and durable behavior.

## Surprises & Discoveries

- Observation: the SDK already has the low-level authoring RPC wrappers needed to create or update functions, but it does not expose a higher-level “deploy this function artifact” entry point.
  Evidence: `crates/modal-rs/src/function.rs` exposes `FunctionService::{precreate,create,create_class}`, while `crates/modal-rs/src/app.rs` separately exposes `AppService::{set_objects,publish,deploy}`.

- Observation: the existing public `FunctionDefinition` type already carries most of the fields needed for a prepared artifact, including `image_id`, `function_serialized`, schedule/retry/webhook metadata, mounts, secrets, and placement.
  Evidence: `FunctionDefinition` in `crates/modal-rs/src/function_authoring.rs`.

- Observation: the blocking gap is not only “package local Rust code” but also “sequence the existing RPCs correctly and return a usable deployed handle”.
  Evidence: current APIs require callers to know the order and coupling between `App`, `FunctionPrecreate`, `FunctionCreate`, app object registration, and app publish/deploy.

- Observation: prior authoring work intentionally deferred decorator-style or framework-style authoring until the crate has a coherent function-definition and packaging story.
  Evidence: `docs/design-docs/rust-native-authoring-metadata.md` and `docs/exec-plans/completed/python-app-authoring-surface.md`.

- Observation: live authoring create/update already has one known control-plane sharp edge: sparse update mode can return an internal error in the current environment.
  Evidence: `docs/exec-plans/todo/modalrs-sdk-function-authoring-and-map-parity.md` records a reproducible Modal internal error (`U4VO3Y0E`) when `MODALRS_FUNCTION_TEST_RUN_AUTHORING_CREATE=1` is enabled.
- Observation: the upstream Python client sends either `FunctionCreateRequest.function` or `FunctionCreateRequest.function_data`, not both, for the normal single-image/single-resource path.
  Evidence: `modal/_functions.py` asserts XOR semantics before `FunctionCreate`; Rust live validation stopped failing with internal errors after `FunctionCreateSpec::to_request()` stopped populating both fields.
- Observation: the upstream Python client always fills `implementation_name`, `app_name`, and default Pickle/CBOR supported formats for ordinary serialized functions.
  Evidence: `modal/_functions.py` populates those fields in the `api_pb2.Function` payload; the Rust builder now mirrors those defaults.
- Observation: prepared serialized-function fixtures are sensitive to Python-version compatibility between local serialization and the remote image.
  Evidence: an out-of-band Python control run against `agpy i id --codex` failed with `The 'double' Function (using serialized=True) was defined with Python 3.13, but its Image has 3.12`; a Python 3.13 image (`im-2Qd26LaGAeBXWzCdUkMbG2`) fixed live Rust validation.

## Decision Log

- Decision: Scope this plan to prepared remote-function artifacts, not automatic local code packaging.
  Rationale: prepared-artifact deployment is achievable with existing protocol evidence and current SDK surfaces. Local Rust function packaging is a larger architectural problem and should not block a useful first end-to-end deployment API.
  Date/Author: 2026-03-10 / Codex

- Decision: Build the new surface as an additive deployment helper over existing `AppService` and `FunctionService` primitives rather than replacing those primitives.
  Rationale: the low-level APIs are still useful for advanced callers and tests. The missing feature is composition and ergonomics, not a lack of underlying RPC coverage.
  Date/Author: 2026-03-10 / Codex

- Decision: Return a deployed `Function` handle plus deployment metadata from the high-level deployment flow.
  Rationale: the observable value of this feature is that a caller can deploy and then immediately invoke the resulting function without manually re-looking it up and reconstructing tags or IDs.
  Date/Author: 2026-03-10 / Codex

- Decision: Keep “how do I produce `function_serialized` bytes from local Rust code?” explicitly out of scope for this plan and document that as a separate follow-on design problem.
  Rationale: there is no stable Rust-native answer for local packaging today, and pretending otherwise would make the public API misleading.
  Date/Author: 2026-03-10 / Codex

- Decision: Treat a design doc as part of the deliverable, not optional documentation.
  Rationale: the line between “prepared artifact deployment” and “local code packaging” needs to stay explicit or future contributors will collapse them back together.
  Date/Author: 2026-03-10 / Codex
- Decision: Default the high-level release path to publish-style release, but keep an explicit deploy-style variant through `PreparedFunctionReleaseMode`.
  Rationale: `AppPublish` is the richer “release to workspace” path because it carries function and definition mappings plus warnings, while `AppDeploy` still matters for callers that want explicit `set_objects + deploy` semantics.
  Date/Author: 2026-03-10 / Codex
- Decision: Mirror the upstream Python `FunctionCreate` request shape for the common path by sending `function` only, not both `function` and `function_data`.
  Rationale: direct source inspection plus live failures showed the Rust request shape was invalid for the normal create path; aligning with Python removed the internal create errors.
  Date/Author: 2026-03-10 / Codex
- Decision: Keep the ignored live test fixture configurable via `MODALRS_PREPARED_FUNCTION_TEST_IMAGE_ID` and `MODALRS_PREPARED_FUNCTION_TEST_PYTHON`, and document the Python-version requirement through the test behavior.
  Rationale: the default `agpy` Codex image is Python 3.12 in this environment, while local `python3` is 3.13. Serialized fixtures must match the remote Python version.
  Date/Author: 2026-03-10 / Codex

## Outcomes & Retrospective

Initial state: `modal-rs` had the low-level ingredients for prepared function authoring and app lifecycle control, but normal SDK users still had to hand-assemble the RPC sequence and request maps needed to release a function artifact.

Final state: `modal-rs` now exposes a coherent prepared-artifact deployment path on `FunctionService`. Callers can provide a prepared `FunctionDefinition`, choose publish or deploy release semantics, and receive an invocable `Function` handle plus deployment metadata in one typed workflow.

The main implementation lesson was that end-to-end deployment depended on more than new surface area. Live validation exposed request-shape gaps in the earlier authoring layer: `FunctionCreate` needed to follow the Python client's XOR contract (`function` vs `function_data`), and the ordinary serialized-function payload needed `implementation_name`, `app_name`, and default data-format metadata. The live fixture also needed an image whose Python version matched the serializer.

Residual release work: the crate manifest version was intentionally left unchanged. A later release branch or PR merge to `main` still needs the normal crate-version coordination before crates.io publication.

## Context and Orientation

There are three relevant layers in the repository today.

The first layer is authoring payload construction in `crates/modal-rs/src/function_authoring.rs`. That module defines typed builders such as `FunctionDefinition`, `FunctionPrecreateSpec`, and `FunctionCreateSpec`. It already maps Rust-native values into the protobuf request shapes expected by Modal.

The second layer is app lifecycle control in `crates/modal-rs/src/app.rs`. That module can create apps, set object tags, publish an app, deploy an app, and inspect deployment history. This is the layer that turns a collection of object IDs into something published under an app name.

The third layer is invocation in `crates/modal-rs/src/function.rs`. That module can look up deployed functions by name and call them using `remote()`, `spawn()`, `map()`, and polling helpers.

The missing seam between those layers is a cohesive deployment pipeline. Today, a caller who wants to deploy a new remote function must know how to:

1. create or resolve an app,
2. precreate the function handle,
3. create the function definition,
4. register the created object under an app tag,
5. publish or deploy the app,
6. then look the function up again.

That is too much control-plane knowledge to expect from normal SDK users.

In this plan, a “prepared remote function artifact” means a `FunctionDefinition` whose `image_id` and `function_serialized` bytes are already available. It does not mean “a local Rust function pointer” or “source code that the SDK can package automatically”. A “deployment pipeline” means the ordered control-plane sequence that turns that artifact into a published function accessible by name.

This plan builds on earlier conclusions already present in the repository:

- `docs/design-docs/rust-native-authoring-metadata.md`
- `docs/exec-plans/completed/python-app-authoring-surface.md`
- `docs/exec-plans/todo/modalrs-sdk-function-authoring-and-map-parity.md`

The most relevant files for implementation are:

    crates/modal-rs/src/function_authoring.rs
    crates/modal-rs/src/function.rs
    crates/modal-rs/src/app.rs
    crates/modal-rs/src/lib.rs
    crates/modal-rs/tests/function_live.rs
    docs/design-docs/rust-native-authoring-metadata.md
    docs/product-specs/modal-rs-surface.md
    AGENTS.md

## Milestones

### Milestone 1: Deployment design and public API shape

At the end of this milestone, the repository has a design doc that defines the prepared-artifact deployment model, and the target Rust API shape is settled. The main result is clarity, not code volume. A future contributor should be able to read the design doc and immediately understand that the first supported deployment input is a prepared `FunctionDefinition`, not arbitrary local Rust source.

The design must choose where the new high-level API lives. The likely options are:

- `FunctionService` as a new deployment helper,
- a dedicated deployment module/service,
- or a higher-level builder that consumes both `AppService` and `FunctionService`.

Acceptance for this milestone is a written design decision plus corresponding `Decision Log` entries in this plan.

### Milestone 2: Prepared-artifact deployment pipeline

At the end of this milestone, a Rust caller can deploy a prepared function artifact through one typed API call. The API must:

1. resolve or create the target app,
2. precreate the function handle,
3. create the function definition,
4. register the created function ID under an app object tag,
5. publish or deploy the app,
6. return a deployed `Function` handle plus deployment metadata.

The exact API name may vary, but it must be additive and explicit. A plausible target shape is:

    client.functions().deploy_prepared(...).await?

or a dedicated builder/service with equivalent behavior. The result should include the deployed `Function` handle, app info, and any publish/deploy URLs or warnings needed for diagnostics.

Acceptance is behavioral: after deployment, the returned or looked-up function is invocable by name and produces the expected output.

### Milestone 3: Validation, docs, and deferral boundary

At the end of this milestone, offline verification is green, live deployment/invocation validation has been run, and the docs explicitly record what this plan does not solve. The final docs must say plainly that local code packaging is still deferred. That prevents future readers from mistaking “prepared artifact deployment” for “full Rust-native app authoring”.

## Plan of Work

Start by turning the existing low-level story into a coherent design. Update or add a design doc under `docs/design-docs/` that says the next stable authoring subset is deployment of prepared function artifacts. Reuse the existing authoring-metadata doc for context, but do not overload it if the deployment pipeline deserves its own document.

Then define a typed deployment input. The input should not expose raw protobuf messages. It should wrap:

- target app name,
- target environment,
- deployment or publish name,
- object tag for the function,
- `FunctionDefinition`,
- publish/deploy options that are already modeled in `AppPublishOptions` or `AppDeployOptions`.

After the input shape is settled, implement a high-level helper that composes existing app and function operations. Keep the low-level primitives untouched. The helper should internally:

- create or resolve the app,
- call `precreate`,
- call `create`,
- register the function ID in the app’s object map,
- publish or deploy the app,
- look up or construct the deployed `Function` handle to return.

Prefer a dedicated result type that carries the deployed function handle and the deployment metadata produced along the way.

Testing should come in two layers. First add offline unit tests for sequencing and validation. Those tests should verify that missing fields fail early, object tags are set correctly, and publish/deploy options are routed to the correct requests. Second add an ignored live test that deploys a temporary prepared function artifact, invokes it, and then stops or cleans up the temporary app.

Finally update docs and durable notes. The public surface snapshot in `docs/product-specs/modal-rs-surface.md` must mention the new deployment helper. `AGENTS.md` must record the new capability and the still-deferred packaging boundary.

## Concrete Steps

Run all commands from `/Users/mish/sandboxes/modal-rs`.

Inspect the existing authoring and app lifecycle surfaces:

    sed -n '520,1105p' crates/modal-rs/src/function_authoring.rs
    sed -n '1170,1215p' crates/modal-rs/src/function.rs
    sed -n '520,930p' crates/modal-rs/src/app.rs
    sed -n '1,220p' docs/design-docs/rust-native-authoring-metadata.md

During implementation, add and run focused tests such as:

    cargo test -p modal-rs deploy_prepared_function_sequences_create_and_publish -- --exact
    cargo test -p modal-rs deploy_prepared_function_rejects_missing_object_tag -- --exact
    cargo test -p modal-rs deploy_prepared_function_returns_function_handle_metadata -- --exact

Full crate verification after implementation:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release

Ignored live validation to add and run before closing the plan:

    cargo test -p modal-rs deploy_prepared_function_live_roundtrip -- --ignored --exact --nocapture

Expected behavioral transcript after implementation:

    deployed function `double` in app `modalrs-prepared-fn-live`
    object tag `double`
    app publish URL https://...
    invocation result 42

## Validation and Acceptance

Acceptance is met when:

1. There is a documented public Rust API for deploying prepared remote-function artifacts.
2. A caller can deploy a prepared `FunctionDefinition` without manually orchestrating app and function RPCs.
3. The deployment result includes enough information to invoke the function immediately.
4. Offline tests cover request sequencing and validation.
5. At least one ignored live integration test proves a real deploy-by-name then invoke flow against Modal and records cleanup.

The implementation is not complete if it only adds more low-level builders without solving the sequencing problem.

The final implementation report must state:

- whether validation was automated or manual,
- the exact commands run,
- the observed result,
- the resources created,
- the cleanup result.

## Idempotence and Recovery

This plan is safe to implement incrementally because the new API is additive. If the first API shape proves awkward, revise the design doc and this plan before adding more surface area.

Live validation must use uniquely named apps and function tags so cleanup is deterministic. If deployment succeeds but invocation fails, stop the created app and record the app name, function tag, and any created object IDs before retrying. If cleanup fails, report the exact app ID or name and the attempted cleanup command.

Do not attempt to solve local code packaging opportunistically while implementing this plan. That would turn a bounded deployment pipeline into an open-ended architecture task and make restartability worse.

## Artifacts and Notes

Direct evidence gathered before implementation:

    Current building blocks already present:
    - typed authoring payloads: `FunctionDefinition`, `FunctionPrecreateSpec`, `FunctionCreateSpec`
    - app lifecycle: `AppService::{from_name, create, set_objects, publish, deploy}`
    - function invocation: `FunctionService::from_name`, `Function::remote`, `Function::spawn`

    Current missing seam:
    - no single high-level API sequences authoring + object registration + publish/deploy

    Explicitly deferred from this plan:
    - proc-macro or decorator-style authoring
    - automatic serialization of local Rust functions into `function_serialized`
    - framework-specific authoring helpers (ASGI/WSGI/FastAPI-style equivalents)

Implementation and validation evidence:

    New public API:
    - `FunctionService::deploy_prepared(...)`
    - `PreparedFunctionDeploymentSpec`
    - `PreparedFunctionDeploymentResult`
    - `PreparedFunctionReleaseMode`
    - `PreparedFunctionReleaseResult`

    Key implementation fixes discovered during live validation:
    - `FunctionCreateSpec::to_request()` now sends `function` only for the normal path instead of both `function` and `function_data`.
    - `FunctionDefinition` now defaults supported input/output formats for plain functions to Pickle + CBOR and fills `implementation_name`.
    - `FunctionCreateSpec` now carries `app_name` into the `Function` payload.

    Offline verification:
    - `cargo fmt --all` -> success
    - `cargo clippy -p modal-rs -- -D warnings` -> success
    - `cargo test -p modal-rs` -> success (`230` unit tests, `6` doc tests, ignored live tests registered)
    - `cargo build -p modal-rs --release` -> success
    - `python3 scripts/validate-agent-harness.py` -> `agent harness validation passed`

    Focused offline tests added:
    - `cargo test -p modal-rs deploy_prepared_function_ -- --nocapture` -> `5` new unit tests passed

    Live integration validation:
    - `MODALRS_PREPARED_FUNCTION_TEST_IMAGE_ID=im-2Qd26LaGAeBXWzCdUkMbG2 MODALRS_PREPARED_FUNCTION_TEST_PYTHON=python3 cargo test -p modal-rs deploy_prepared_function_live_roundtrip -- --ignored --exact --nocapture` -> passed

    Live resources created:
    - Temporary Rust validation app created by the ignored test with a unique `modalrs-prepared-fn-live-*` name and stopped during cleanup.
    - Temporary Python control apps created during fixture discovery and stopped immediately after use.
    - Compatible Python 3.13 image fixture built during proactive unblocking: `im-2Qd26LaGAeBXWzCdUkMbG2`

    Cleanup result:
    - Ignored Rust live test cleanup: `client.apps().stop(..., AppStopSource::Cli)` succeeded.
    - Python control-app cleanup: `modal app stop <app-name>` attempted immediately after each control run.
    - The reusable image fixture `im-2Qd26LaGAeBXWzCdUkMbG2` was intentionally left in place because the SDK has no image-delete helper and it was needed to complete live validation.

## Interfaces and Dependencies

Potential touched files:

- `crates/modal-rs/src/function.rs`
- `crates/modal-rs/src/function_authoring.rs`
- `crates/modal-rs/src/app.rs`
- `crates/modal-rs/src/lib.rs`
- `crates/modal-rs/tests/function_live.rs`
- one new design doc under `docs/design-docs/`
- `docs/product-specs/modal-rs-surface.md`
- `AGENTS.md`
- `crates/modal-rs/AGENTS.md`

Likely new public types:

    pub struct PreparedFunctionDeploymentSpec { ... }
    pub struct PreparedFunctionDeploymentResult { ... }

Likely new public method, exact placement to be decided in Milestone 1:

    pub async fn deploy_prepared(
        &mut self,
        spec: PreparedFunctionDeploymentSpec,
    ) -> Result<PreparedFunctionDeploymentResult>

The result should contain at least:

- the target `App`,
- the deployed `Function`,
- publish/deploy result metadata,
- any create or publish warnings that materially affect the caller.

This plan depends conceptually on the already-landed authoring metadata and function-authoring work, but it should be independently executable as an additive layer on top of the current main branch.

Change note (2026-03-10 / Codex): Updated at implementation completion to record the shipped deployment API, the upstream-request-shape fixes needed for live `FunctionCreate`, the Python-version/image compatibility discovery for serialized fixtures, the full verification commands, and the remaining release-version coordination note.
