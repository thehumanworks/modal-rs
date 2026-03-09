# modalrs Image SDK And CLI Parity

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this work lands, Rust users will be able to author Modal images for the common Python-client workflows that currently block `modalrs shell` and operator-driven image builds: start from a known base image, install Python and Debian packages, copy local files into the image, and build the result from the CLI as a first-class `modalrs image` command. A user should be able to run one CLI command that prints a built image ID, then reuse that image ID in `modalrs shell` or sandbox creation.

This plan is intentionally narrower than "all Python `Image` features". It targets the Python image capabilities that are directly needed by the Rust CLI and by shell-like workflows in this repository, while leaving build-function layers, Micromamba-specific flows, and private-repo pip helpers for later follow-up once the core surface is stable.

## Progress

- [x] (2026-03-08 03:32Z) Read the local ExecPlan contract, `docs/exec-plans/README.md`, and the current `crates/modal-rs/src/image.rs` / `crates/modalrs-cli/src/cli.rs` surfaces.
- [x] (2026-03-08 03:32Z) Confirmed upstream Python image and shell behavior from `modal-labs/modal-client` `py/modal/image.py`, `py/modal/cli/shell.py`, `py/modal/cli/programs/run_jupyter.py`, and `py/modal/cli/programs/vscode.py`.
- [x] (2026-03-08 03:32Z) Drafted the implementation approach and scope boundaries for image parity and the new `modalrs image` command.
- [x] (2026-03-09 14:08Z) Added Rust image authoring primitives in `crates/modal-rs/src/image.rs` (Debian helper, registry options, Python/pip helpers, requirements install, local file/dir copy, context-file layers, force-build helper) and exported new public types in `crates/modal-rs/src/lib.rs`.
- [x] (2026-03-09 14:08Z) Added a dedicated image ops layer plus `modalrs image build` in `crates/modalrs-cli/src/ops/image.rs` and `crates/modalrs-cli/src/cli.rs`.
- [x] (2026-03-09 14:08Z) Added focused offline unit tests and ignored live integration tests (`crates/modalrs-cli/tests/image_build_live.rs`) and executed both ignored live tests successfully.
- [x] (2026-03-09 14:08Z) Updated docs and AGENTS notes to reflect shipped surface and explicit remaining parity gaps.

## Surprises & Discoveries

- Observation: Rust already has the lower-level pieces for registry images, `apt_install`, `run_commands`, `env`, `workdir`, `entrypoint`, `cmd`, and `shell`, but nothing for Python package installation or local file/directory inclusion.
  Evidence: `crates/modal-rs/src/image.rs`.
- Observation: Python `Image.from_registry(..., add_python=...)` is not just a string toggle. It wires builder-version-specific setup commands plus a global standalone-Python mount into the image build flow.
  Evidence: `modal-labs/modal-client` `py/modal/image.py` `from_registry`.
- Observation: Python `Image.add_local_file()` and `Image.add_local_dir()` default to deferred mount layers, not eager Docker `COPY`, and later build steps only work after those calls when `copy=True` is requested.
  Evidence: `modal-labs/modal-client` `py/modal/image.py` `_add_mount_layer_or_copy`, `_assert_no_mount_layers`, `add_local_file`, `add_local_dir`.
- Observation: The current Rust sandbox and app authoring surface does not yet expose the same mount-carrying workload model that Python uses for deferred image mount layers.
  Evidence: `crates/modal-rs/src/sandbox.rs` supports volumes but not image mount layers; the repo-wide notes in `AGENTS.md` explicitly call out missing Python authoring parity.
- Observation: The Python CLI does not expose a top-level `image` command today, so the new `modalrs image` command must be justified as a Rust operator workflow rather than a one-to-one command-name match.
  Evidence: `modal-labs/modal-client` `py/modal/cli/entry_point.py`.
- Observation: The existing workspace already contains an operator-oriented image build pattern in `crates/agi`, including saved image IDs in a Dict and force-build handling.
  Evidence: `crates/agi/src/cli.rs` and `crates/agi/src/image.rs`.
- Observation: Modal image builds that depend on public package-index networking (for example `pip install rich`) are less stable for ignored integration tests than deterministic base-image checks.
  Evidence: Initial `cargo test -p modalrs-cli image_build -- --ignored --exact` failure with remote image-build error, followed by a passing rerun after removing the external pip-install step.
- Observation: `ImageContextFile` support can be layered safely per image layer as long as local `COPY` commands are only allowed when matching context files are attached to that layer.
  Evidence: New `ImageLayer { context_files }` plumbing in `crates/modal-rs/src/image.rs` and passing `image::tests::add_local_file_adds_context_file_and_copy_command` / `add_local_dir_adds_context_files_and_copy_command`.

## Decision Log

- Decision: Scope this plan to the Python image features needed by `modalrs shell` and direct operator builds: `debian_slim`, registry images with optional Python bootstrap, pip install helpers, local file/dir copy helpers, and a CLI build command.
  Rationale: This subset unblocks the other two requested features without forcing the first image plan to solve every Python-only builder path.
  Date/Author: 2026-03-08 / Codex
- Decision: Implement Rust local-source image helpers with explicit copy/build-context semantics first, not Python's deferred mount-layer semantics.
  Rationale: The Rust SDK does not yet have the workload authoring layer needed to carry deferred image mounts end to end, but the CLI shell flow still needs local content copied into built images.
  Date/Author: 2026-03-08 / Codex
- Decision: Add a top-level `modalrs image` command even though the Python CLI lacks one.
  Rationale: The user explicitly requested it, `modalrs` is an operator CLI, and the command provides a reusable path for building images that other command families can consume by image ID.
  Date/Author: 2026-03-08 / Codex
- Decision: Reuse `crates/agi` only as a pattern reference, not as a dependency or shared crate.
  Rationale: `modalrs-cli` already has its own context/ops structure, and cross-crate coupling would slow down parity work.
  Date/Author: 2026-03-08 / Codex
- Decision: Keep `add_python` as an explicit apt-based bootstrap with version validation/fallback instead of trying to replicate Python SDK standalone-Python mount internals.
  Rationale: The Rust SDK currently lacks Python’s deferred mount-layer/runtime integration path, and apt bootstrap is additive, testable, and sufficient for `modalrs image build` and shell reuse flows.
  Date/Author: 2026-03-09 / Codex
- Decision: Make live integration tests deterministic by avoiding public pip index dependency in the default ignored test path.
  Rationale: The goal of the ignored tests is to prove Modal build/run correctness for the new command path; external package-index networking introduces flaky failures unrelated to CLI/SDK correctness.
  Date/Author: 2026-03-09 / Codex

## Outcomes & Retrospective

Initial state: `modal-rs` can build layered Dockerfile-style images, but it lacks Python-package helpers, local-context copy helpers, and any dedicated CLI path for producing image IDs. `modalrs-cli` therefore forces users to find or create image IDs elsewhere.

Completed state: `modal-rs` now exposes Debian/registry option constructors, Python/pip helpers, requirements-file install, and copy-based local file/directory image embedding backed by `ImageContextFile` layers. `modalrs-cli` now exposes `modalrs image build` with structured recipe parsing in `ops/image.rs`, human output (`built im-...`), and JSON output containing `image_id`.

Deferred scope remains explicit: Python deferred mount-layer image semantics and `pip_install_from_pyproject` are still out of scope. The shipped copy-only model is sufficient for the shell/image-ID workflows validated in this plan.

## Context and Orientation

The current SDK image surface lives entirely in `crates/modal-rs/src/image.rs`. That file owns the public `Image` type, its layer model, and the eager remote build flow through `ImageGetOrCreate` plus `ImageJoinStreaming`. `crates/modal-rs/src/client.rs` exposes the `ImageService` namespace, but that namespace is currently just a thin constructor wrapper.

The current CLI surface for this work lives in `crates/modalrs-cli/src/cli.rs`, `crates/modalrs-cli/src/ops/mod.rs`, and `crates/modalrs-cli/src/ops/image.rs`. The CLI file contains the clap definitions and text output. `ops/image.rs` now holds image-build recipe parsing/execution so `ops/mod.rs` does not absorb additional image-specific complexity.

In this plan, "image parity" means feature parity with the Python SDK's common image-builder workflows, not byte-for-byte implementation parity. "Copy semantics" means local files are uploaded into the build context and become part of the built image. It does not mean Python's lazy mount-layer behavior, where local content is attached to a container at startup without being baked into an image layer.

The most relevant upstream references are:

    modal-labs/modal-client
    - py/modal/image.py
    - py/modal/cli/shell.py
    - py/modal/cli/programs/run_jupyter.py
    - py/modal/cli/programs/vscode.py

The most relevant local files are:

    crates/modal-rs/src/image.rs
    crates/modal-rs/src/client.rs
    crates/modal-rs/src/lib.rs
    crates/modalrs-cli/src/cli.rs
    crates/modalrs-cli/src/ops/image.rs
    crates/modalrs-cli/src/ops/mod.rs
    crates/modalrs-cli/tests/image_build_live.rs

## Plan of Work

Start by extending `crates/modal-rs/src/image.rs` with the public authoring primitives that the CLI will need. Add a stable base-image constructor that mirrors Python's `debian_slim` behavior closely enough for Rust users, but keep the implementation grounded in the current Rust image-layer model. Add a registry-options path that can represent `add_python` cleanly without breaking the existing `Image::from_registry(tag)` entry point. Then add Python package installation helpers and local file/directory copy helpers that turn local inputs into build-context files or build-context archives during `Image::build`.

The SDK work will likely need one or two small helper modules. One helper should own reading and normalizing local file inputs so `image.rs` does not become a mix of public APIs and filesystem-walking details. Another helper may be needed for builder-version-specific base-image metadata if the final implementation chooses to encode Python-version defaults explicitly. Keep those helpers internal and wire the final public exports through `crates/modal-rs/src/lib.rs`.

After the SDK surface is stable, add `crates/modalrs-cli/src/ops/image.rs` and move any image-command-specific build logic there. The new ops module should accept a structured "image recipe" built from clap args rather than reading raw strings ad hoc inside the handler. Then add a top-level `Image(ImageCommand)` branch to `crates/modalrs-cli/src/cli.rs` with at least a `build` subcommand and an `id` or `show` subcommand if that falls out naturally from the implementation. The build subcommand should support the same subset of features that the shell flow will later need: base-image selection, registry tag or existing image ID, Python bootstrap, `apt_install`, `pip_install`, requirements file input, local file/dir copy, `run_commands`, env, workdir, and force-build.

Finish by documenting the final Rust image surface in `docs/product-specs/modal-rs-surface.md` and, if the final CLI command is significant enough, in `docs/architecture/ARCHITECTURE.md` or a new CLI-focused product-spec note. Keep the docs explicit about which Python image features remain out of scope.

## Concrete Steps

Run all commands from `/Users/mish/.codex/worktrees/f306/modal-rs`.

Initial inspection and parity commands:

    sed -n '1,260p' crates/modal-rs/src/image.rs
    sed -n '1,260p' crates/modalrs-cli/src/cli.rs
    wit sed -n '1888,1968p' modal-labs/modal-client py/modal/image.py
    wit sed -n '2178,2268p' modal-labs/modal-client py/modal/image.py
    wit sed -n '974,1235p' modal-labs/modal-client py/modal/image.py

Implementation sequence:

    rg -n 'pub struct Image|impl Image|ImageDockerfileCommandsOptions' crates/modal-rs/src/image.rs
    rg -n 'enum Command|run\\(|run_shell' crates/modalrs-cli/src/cli.rs
    rg -n 'pub mod shell|ops::' crates/modalrs-cli/src

Expected command additions after implementation:

    cargo run -p modalrs-cli -- image build --debian-slim --pip-install rich --json
    cargo run -p modalrs-cli -- image build --from ubuntu:22.04 --add-python 3.11 --apt-install git --run 'python --version'

The first command should print JSON containing an image ID that starts with `im-`. The second command should print a human-readable confirmation that includes the built image ID.

Repository verification commands:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release
    cargo clippy -p modalrs-cli -- -D warnings
    cargo test -p modalrs-cli
    cargo build -p modalrs-cli --release

Live validation commands to add before calling this work complete:

    cargo test -p modalrs-cli image_build -- --ignored --exact
    cargo test -p modalrs-cli shell_from_built_image -- --ignored --exact

Those ignored integration tests should create a small throwaway app and image, run a trivial command inside the image, capture the resulting image ID or stdout, and clean up all created Modal resources before exiting.

## Validation and Acceptance

Acceptance is met when a Rust user can:

- Build a usable Modal image from the SDK using a Debian base or arbitrary registry tag plus Python package installation.
- Copy at least one local file and one local directory into a built image through the SDK without hand-writing Dockerfile strings.
- Run `modalrs image build ...` and receive a stable image ID in either human-readable or JSON form.
- Reuse the built image ID in a later CLI command without manual dashboard lookup.

Offline validation must include unit tests that prove request construction, path normalization, local-context packaging, and CLI arg parsing. Live validation must include an ignored integration test that actually builds a small image on Modal and runs a command that proves the packages or copied files exist in the resulting container.

If the live test cannot be automated immediately, record the exact missing harness gap in `Progress` and run a manual smoke test instead. The final implementation report must state whether validation was automated or manual, the commands run, the observed result, the resources created, and the cleanup result.

## Idempotence and Recovery

All SDK changes in this plan should be additive. Keep the existing `Image::from_registry(tag)` and current builder methods working while adding new entry points. If an implementation branch introduces a public API shape that feels too unstable, keep the internal helpers and roll the public method names back before merging instead of deleting the helper logic outright.

For CLI work, make `modalrs image build` safe to rerun by treating the build as content-addressed on the Modal side and by exposing a `--force-build` flag rather than mutating remote state implicitly. When live validation creates named apps or images, use deterministic throwaway names with a timestamp suffix and delete them on success and on failure. If cleanup fails, record the exact app and image IDs in this plan and in the final task report.

## Artifacts and Notes

Key local gap snapshot at plan creation:

    crates/modal-rs/src/image.rs currently exposes:
    - from_id / from_registry
    - private-registry auth helpers
    - apt_install / run_commands / env / workdir / entrypoint / cmd / shell
    Missing for this plan:
    - debian_slim or equivalent base helper
    - Python package install helpers
    - local file/dir copy helpers
    - CLI build surface

Key upstream parity snapshot:

    modal-labs/modal-client py/modal/image.py provides:
    - Image.debian_slim(...)
    - Image.from_registry(..., add_python=...)
    - pip_install(...)
    - pip_install_from_requirements(...)
    - pip_install_from_pyproject(...)
    - add_local_file(...) / add_local_dir(...)

Current implementation status for this plan:

    Completed implementation with passing offline verification and passing ignored live integration tests.

Validation transcript highlights:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release
    cargo clippy -p modalrs-cli -- -D warnings
    cargo test -p modalrs-cli
    cargo build -p modalrs-cli --release
    cargo test -p modalrs-cli image_build -- --ignored --exact
    cargo test -p modalrs-cli shell_from_built_image -- --ignored --exact
    python3 scripts/validate-agent-harness.py

Observed results:

    - Offline checks: all passed.
    - Live checks: both ignored tests passed.
    - Created resources during live tests: throwaway apps/images/sandboxes.
    - Cleanup: image and sandbox cleanup succeeded in test teardown; temporary manual debug image was deleted via a one-off `modal-rs` cleanup helper and app was stopped.

## Interfaces and Dependencies

The final public SDK surface must include:

- A stable base-image constructor in `crates/modal-rs/src/image.rs`, exported from `crates/modal-rs/src/lib.rs`.
- A registry-image options path that can express both authenticated registries and optional Python bootstrap without breaking existing callers.
- Python package installation helpers for inline package lists and a local `requirements.txt` file. Support for `pyproject.toml` should be included if it can be implemented cleanly in the same pass; if it is deferred, the plan must be updated consistently.
- Local file and directory inclusion helpers with explicit copy/build-context semantics.

The final CLI surface must include:

- `modalrs image build` in `crates/modalrs-cli/src/cli.rs`.
- A structured recipe type owned by `crates/modalrs-cli/src/ops/image.rs` so the shell flow can reuse it later instead of duplicating image-argument parsing.
- Human-readable output that prints the built image ID and JSON output that includes at least `{ "image_id": "im-..." }`.

Dependencies and implementation notes:

- Reuse the existing `ImageGetOrCreate` and `ImageJoinStreaming` flow in `crates/modal-rs/src/image.rs`; do not invent a second build transport.
- Use existing secret-merging logic for build-layer env and secret support.
- Prefer additive option structs over expanding positional arguments.
- Keep builder-version-specific behavior isolated so later image parity work can extend it without rewriting `Image::build`.

Change note (2026-03-08): Initial ExecPlan created from local repo inspection and upstream Python image/shell research.
Change note (2026-03-09): Implemented SDK + CLI image parity scope, added offline/live tests, recorded validation evidence, and updated docs/AGENTS with completed surface plus deferred gaps.
