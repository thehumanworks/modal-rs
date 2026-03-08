# modalrs Shell Flow Parity

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this work lands, `modalrs` will have a complete top-level shell workflow instead of only the current attach-to-existing-sandbox path. A user will be able to run `modalrs shell` to either attach to a running sandbox/task or launch a new shell-ready sandbox from an existing image ID or an inline image recipe, with volumes, secrets, local files, and resource-selection flags supplied directly at the CLI.

The "complete" target in this repository is direct Modal parity for workflows that can be expressed with the Rust SDK. It does not mean importing Python modules or Python function specs locally the way the official Python CLI does. The final CLI must be complete within the Rust SDK's own authoring boundary and must preserve the current `modalrs sandbox shell <id>` attach behavior as a thin alias or compatibility path.

## Progress

- [x] (2026-03-08 03:32Z) Read the local `modalrs-cli` shell implementation in `crates/modalrs-cli/src/ops/shell.rs` and the existing sandbox commands in `crates/modalrs-cli/src/cli.rs`.
- [x] (2026-03-08 03:32Z) Confirmed upstream Python shell behavior from `modal-labs/modal-client` `py/modal/cli/shell.py` and `py/test/cli_shell_test.py`.
- [x] (2026-03-08 03:32Z) Identified the SDK gaps that block a full Rust shell flow: sandbox resource knobs, mounts/local files, and a reusable image recipe parser.
- [x] (2026-03-08 03:32Z) Drafted the target command model and explicit out-of-scope boundary for Python function-ref imports.
- [ ] Extend the SDK and/or CLI ops layer so a shell launch can create a new sandbox with image, mounts, secrets, and resource options.
- [ ] Add a top-level `modalrs shell` command with attach and launch modes.
- [ ] Keep `modalrs sandbox shell <id>` working as an alias or thin wrapper.
- [ ] Add parser tests, offline ops tests, and an ignored live integration test for attach and launch flows.
- [ ] Update docs and AGENTS notes with the final shell contract and remaining parity gaps.

## Surprises & Discoveries

- Observation: `modalrs-cli` already has a robust PTY/non-PTY exec-stream path, but it only targets an existing sandbox ID.
  Evidence: `crates/modalrs-cli/src/ops/shell.rs`.
- Observation: Python `modal shell` supports three distinct ref modes: attach to running `sb-`/`ta-`, launch from an `im-` image ID, or launch from a Python function reference. Each mode explicitly rejects incompatible flags.
  Evidence: `modal-labs/modal-client` `py/modal/cli/shell.py` and `py/test/cli_shell_test.py`.
- Observation: The repo-level notes already document that `modal-rs` lacks the Python-side authoring/import layer needed for `modal shell path.py::func`.
  Evidence: `AGENTS.md` "Official CLI parity gaps".
- Observation: The current Rust `SandboxOptions` do not expose CPU, memory, GPU, cloud, region, mount, or network-file-system knobs that Python shell uses when launching a fresh container.
  Evidence: `crates/modal-rs/src/sandbox.rs` and `AGENTS.md`.
- Observation: The current CLI already has a natural place to centralize shell-specific behavior: `crates/modalrs-cli/src/ops/shell.rs`, and it already avoids the older `crates/agi` app-bound shell lookup logic.
  Evidence: `crates/modalrs-cli/src/ops/shell.rs` versus `crates/agi/src/shell.rs`.

## Decision Log

- Decision: The new user-facing entry point is top-level `modalrs shell`, and `modalrs sandbox shell <id>` becomes a compatibility alias over the same attach implementation.
  Rationale: The user explicitly asked for a complete shell flow, and a top-level command matches user expectations better than hiding all shell behavior under `sandbox`.
  Date/Author: 2026-03-08 / Codex
- Decision: Scope launch-mode parity to image IDs and inline image recipes, not Python function references.
  Rationale: Python function-ref launch depends on local Python import/discovery machinery that this repository does not have and is already documented as out of scope.
  Date/Author: 2026-03-08 / Codex
- Decision: Make the shell launch path reuse the image-recipe parser from the image plan instead of defining shell-only image flags.
  Rationale: Shell and image build workflows need the same image authoring subset, and duplicate parsers will drift.
  Date/Author: 2026-03-08 / Codex
- Decision: Treat running `sb-` and `ta-` references as attach mode with strict validation that rejects image and resource flags, mirroring the Python CLI.
  Rationale: That behavior is already proven in Python and prevents ambiguous or silently ignored flags.
  Date/Author: 2026-03-08 / Codex

## Outcomes & Retrospective

Initial state: `modalrs-cli` can only exec into an already running sandbox through `modalrs sandbox shell <id>`. There is no top-level shell flow, no launch mode, and no shared image/resource parser.

Target state: `modalrs shell` can:

- attach to an existing sandbox ID,
- attach to a running task ID if that path is implemented cleanly,
- launch a new shell-ready sandbox from an image ID or inline image recipe,
- apply volumes, secrets, local files, and resource-selection flags when launching,
- surface the resulting shell session through the existing PTY-safe exec transport.

The final retrospective should record whether task-ID attach landed, which launch flags shipped, and which remaining Python-only behaviors still require a future Rust authoring layer.

## Context and Orientation

The existing shell transport code is in `crates/modalrs-cli/src/ops/shell.rs`. It already handles PTY sizing, batched stdin forwarding, stdout/stderr streaming, and exit-status handling for a running sandbox exec. The current command parser that feeds it lives in `crates/modalrs-cli/src/cli.rs` under `SandboxSubcommand::Shell`.

Launching a new shell-ready sandbox requires code outside that transport module. The current sandbox creation logic in `crates/modalrs-cli/src/ops/mod.rs` only supports a named app plus image ID and open-port settings. The SDK side lives in `crates/modal-rs/src/sandbox.rs`, where `SandboxOptions` currently cover timeouts, env, secrets, workdir, ports, snapshot opt-in, and volume mounts, but not the resource knobs or mount families the Python shell flow expects.

In this plan, an "attach shell" means opening an exec session in a running container. A "launch shell" means creating a fresh sandbox whose entrypoint is shell-compatible, waiting for it to be ready, and then opening the exec session. A "task ID" is a running Modal container ID with the `ta-` prefix. A "sandbox ID" is a sandbox object ID with the `sb-` prefix.

The most relevant files are:

    crates/modalrs-cli/src/cli.rs
    crates/modalrs-cli/src/context.rs
    crates/modalrs-cli/src/ops/mod.rs
    crates/modalrs-cli/src/ops/shell.rs
    crates/modal-rs/src/sandbox.rs
    crates/modal-rs/src/image.rs
    crates/modal-rs/src/client.rs
    modal-labs/modal-client py/modal/cli/shell.py
    modal-labs/modal-client py/test/cli_shell_test.py

## Plan of Work

First, define the target command contract in `crates/modalrs-cli/src/cli.rs`. Add a top-level `Shell(ShellCommand)` branch with a single optional positional reference and a set of launch-only flags for image and sandbox configuration. The parser must classify user input into one of three modes: attach by sandbox ID, attach by task ID, or launch a new shell sandbox. Keep the attach-only validation near the parser or in a dedicated mode classifier so incompatible flags fail before any Modal calls begin.

Next, refactor the ops layer. Keep the existing PTY/stdio transport in `crates/modalrs-cli/src/ops/shell.rs`, but add a higher-level shell coordinator that can either resolve an attach target or create a new sandbox before delegating to the transport. The creation path should reuse the shared image recipe type from the image plan and should centralize sandbox naming, default app naming, timeouts, and cleanup behavior. If the new launch path requires SDK support that does not exist yet, extend `crates/modal-rs/src/sandbox.rs` in the same change so the CLI does not resort to raw protobuf payloads.

Then add the missing SDK knobs for shell creation. At minimum, support CPU, memory, GPU, cloud, region, secrets, volume mounts, and either mount or local-copy inputs that let the user carry local files into the shell environment. Prefer typed option structs that can be reused by later CLI and SDK work. If network file systems are included in the final launch flags, route them through the new typed surface rather than stringly typed maps inside the CLI.

Finally, update the current `sandbox shell` subcommand so it forwards into the new shell coordinator instead of owning a separate code path. That keeps the transport behavior identical while consolidating validation and future maintenance.

## Concrete Steps

Run all commands from `/Users/mish/sandboxes/modal-rs`.

Key inspection commands:

    sed -n '1,260p' crates/modalrs-cli/src/ops/shell.rs
    sed -n '1,240p' crates/modalrs-cli/src/cli.rs
    sed -n '1,220p' crates/modal-rs/src/sandbox.rs
    wit sed -n '1,360p' modal-labs/modal-client py/modal/cli/shell.py
    wit rg -C 4 -g 'py/test/cli_shell_test.py' 'modal shell|--image|--add-python|--volume|--secret|--add-local|im-' modal-labs/modal-client

Expected user-facing commands after implementation:

    cargo run -p modalrs-cli -- shell sb-123 --cmd 'echo hello'
    cargo run -p modalrs-cli -- shell ta-123 --cmd 'echo hello'
    cargo run -p modalrs-cli -- shell im-123 --cmd 'python -V'
    cargo run -p modalrs-cli -- shell --debian-slim --pip-install rich --cmd 'python -c "import rich; print(rich.__version__)"'
    cargo run -p modalrs-cli -- shell --from ubuntu:22.04 --add-python 3.11 --volume my-vol --secret my-secret

Expected behavior:

- The first two commands attach without creating a new sandbox.
- The third command launches a fresh sandbox from an existing image ID.
- The fourth and fifth commands build or resolve the requested image recipe, create a fresh sandbox, and then start the shell session.
- Passing launch-only flags with `sb-` or `ta-` must fail with a clear validation error instead of being ignored.

Repository verification commands:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release
    cargo clippy -p modalrs-cli -- -D warnings
    cargo test -p modalrs-cli
    cargo build -p modalrs-cli --release

Live validation commands to add before completion:

    cargo test -p modalrs-cli shell_attach_existing_sandbox -- --ignored --exact
    cargo test -p modalrs-cli shell_launch_new_sandbox -- --ignored --exact

The launch integration test should create a temporary app, build or resolve a tiny shell image, launch a sandbox, run a non-interactive command, assert on stdout, and then terminate and clean up the sandbox and app.

## Validation and Acceptance

Acceptance is met when:

- `modalrs shell <sb-id>` opens an exec session in a running sandbox and returns the target command's exit status.
- `modalrs shell <ta-id>` does the same for a running task if task attach is included in the implementation.
- `modalrs shell <im-id>` launches a fresh sandbox from that image and opens the shell session.
- `modalrs shell` with inline image flags can launch a fresh sandbox without first visiting the dashboard or hand-building an image elsewhere.
- Launch-only flags are rejected in attach mode and image-selection flags are validated consistently.

Offline tests must cover mode classification, clap parsing, validation errors, and non-interactive shell execution logic. Live validation must prove both an attach flow and a launch flow against real Modal infrastructure. Because shell is runtime behavior, lint/build/unit tests alone are not sufficient.

The final implementation report must state whether validation was automated or manual, the exact commands run, the observed result, the resources created, and the cleanup result. If one of the live flows is not yet automatable, the missing harness gap must be called out explicitly.

## Idempotence and Recovery

Attach mode is naturally idempotent because it does not create resources. Launch mode must be written so failed runs leave behind at most one clearly named temporary app and sandbox that can be terminated and deleted safely. Prefer deterministic names with a timestamp suffix so cleanup commands can be replayed.

When refactoring the current `sandbox shell` path, keep the low-level transport untouched until the new coordinator is tested. If the new top-level parser or mode classifier causes regressions, route both command families back to the old attach-only path temporarily instead of modifying the PTY transport further. If launch-mode SDK changes become too invasive, land the top-level attach parity first and split launch parity into a clearly marked remaining item in `Progress`.

## Artifacts and Notes

Current local shell snapshot:

    modalrs-cli currently provides:
    - modalrs sandbox shell <sandbox-id>
    - PTY-safe streaming transport in ops/shell.rs
    Missing:
    - top-level shell command
    - launch mode from image ID or image recipe
    - task-ID attach
    - shared validation for ref modes

Current upstream Python shell snapshot:

    modal shell supports:
    - running sb-/ta- attach
    - image-ID launch
    - Python function-ref launch
    - validation that forbids incompatible flags per mode

Current implementation status for this plan:

    Planning only. No code changes or validation commands have been run yet.

## Interfaces and Dependencies

The final CLI surface must include:

- A top-level `shell` command in `crates/modalrs-cli/src/cli.rs`.
- A mode classifier that distinguishes attach-by-sandbox, attach-by-task, and launch-new-shell modes.
- A reusable image recipe input that is shared with the `modalrs image` command instead of duplicated.
- A compatibility `sandbox shell` path that delegates to the same attach implementation.

The final SDK and ops dependencies must include:

- The existing exec-stream transport in `crates/modalrs-cli/src/ops/shell.rs`.
- Typed sandbox creation inputs in `crates/modal-rs/src/sandbox.rs` for every launch flag that ships.
- Existing secret, volume, and image services rather than raw protobuf calls from the CLI.

Prescriptive implementation details:

- Keep resource and image parsing out of `cli.rs` beyond clap definitions. The CLI file should construct typed requests and hand them to ops code.
- Reject unsupported Python-function-ref shells explicitly in Rust with a clear message rather than silently accepting the syntax.
- Reuse the same non-interactive and PTY execution path for both attach and launch once a sandbox target exists.

Change note (2026-03-08): Initial ExecPlan created from local shell implementation review and upstream Python shell research.
