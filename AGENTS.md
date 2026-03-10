# Repository Guidelines

## Workspace layout

This repository is a Rust workspace focused on the `modal-rs` SDK crate.

- `Cargo.toml`: workspace manifest (`edition = "2024"`).
- `crates/modal-rs/`: main SDK crate.
- `docs/`: repository knowledge system of record.
  - `docs/architecture/ARCHITECTURE.md`: top-level architecture map.
  - `docs/design-docs/`: design decisions and operating beliefs.
  - `docs/product-specs/`: parity and product behavior specifications.
  - `docs/references/`: cross-SDK and external references.
  - `docs/exec-plans/`: active/completed execution plans and tech debt tracking.
  - `docs/quality/QUALITY_SCORE.md`: quality baseline and drift tracking.
  - `docs/quality/integration-validation.md`: live validation and cleanup runbook.
- `crates/modal-rs/adrs/`: architecture decision records.

## Build, test, lint

**Always use `--release` for all `cargo build` invocations unless the user explicitly says
otherwise.**

Common commands:

- `make verify`
- `make pre-commit`
- `make integration APP=<existing-app-name>`
- `make install-hooks`
- `cargo build -p modal-rs --release`
- `cargo test -p modal-rs`
- `cargo fmt --all`
- `cargo clippy -p modal-rs -- -D warnings`
- `python3 scripts/validate-agent-harness.py`

## Standard Agent Workflow

For each task, follow this sequence unless the request explicitly says otherwise:
1) Read the problem and inspect relevant files.
2) Plan the work and create clear subtasks.
3) Research/confirm behavior against docs or repo specs as needed.
4) Write tests and code (prefer tests first when feasible).
5) Run `cargo fmt --all`, `cargo clippy -p modal-rs -- -D warnings`, `cargo test -p modal-rs`, and `cargo build -p modal-rs --release`.
6) When a change affects runtime behavior, CLI behavior, auth, networking, sandbox behavior, persistence, or any external integration, run the tightest meaningful end-to-end validation before claiming completion:
   - prefer an automated integration test when a harness exists;
   - otherwise run a manual integration smoke test against the real workflow;
   - if the change adds a new way to integrate with Modal or a new Modal integration point, add an automated ignored integration test for it and run the full integration suite;
   - proactive unblocking is required: if a live test is missing fixture inputs (for example app name, image ID, secret name, pubkey path, or env var), do not stop at the first missing variable; first try to discover and set viable fixtures from local context (for example `~/.modal.toml`, `agpy i id --codex`, `modalrs app list --json`, `modalrs secret list --json`, default `~/.ssh/*.pub`) and then rerun the validation;
   - only report validation as blocked after those discovery attempts fail, and include the exact discovery commands attempted plus the blocking error;
   - do not treat unit tests, lint, or builds as sufficient substitutes when a live execution path exists;
   - for sandbox-based validation, get a Codex-compatible image ID with `agpy i id --codex`;
   - clean up every resource created during validation before finishing, and if cleanup fails, report the exact resource IDs, attempted cleanup, and what remains.
7) Update `docs/` indexes/specs/plans and AGENTS guidance when behavior or expectations change.

Prefer the `Makefile` entry points for repeatable local verification and hook installation:

- `make verify`: full local verification sweep, including the agent-harness validation script.
- `make pre-commit`: formatting check, lints, and tests for commit-time verification; this intentionally does **not** run live integration tests.
- `make integration APP=<existing-app-name>`: full ignored integration-test suite for `modalrs-cli`; the SSH test is the first member of that suite.
- `make install-hooks`: configure `core.hooksPath` to use the tracked `.githooks/pre-commit` hook.

## Integration Validation

Treat implementation as incomplete until the tightest meaningful validation has been run.

- If a task changes behavior that can be exercised end to end, agents must run either:
  - an automated integration test, or
  - a manual integration smoke test when no automated harness exists.
- Prefer the smallest practical live fixture.
- When a feature introduces a new way to integrate with Modal, add an automated ignored integration test for that integration path and run the full integration suite before claiming completion.
- Verify user-visible behavior, not only command exit status.
- Final responses must state:
  - whether validation was automated or manual,
  - the command(s) run,
  - the observed result,
  - the resources created,
  - the cleanup result.
- If meaningful integration validation is not possible, say so explicitly and list the missing validation.
- Before claiming integration validation is not possible, agents must proactively attempt to unblock missing fixtures/credentials using locally discoverable sources and rerun validation once.
- See `docs/quality/integration-validation.md` for the repo runbook.
- Validate this harness contract itself with `python3 scripts/validate-agent-harness.py`.
- Install the tracked Git hook with `make install-hooks`; the hook runs `make pre-commit` and does not run live integration tests.

## Worktrees

- When a task references a specific git worktree path, run all commands from that worktree root and confirm with `git status --porcelain`.
- Prefer absolute paths in `apply_patch` edits when multiple worktrees are present, to avoid accidentally editing a different checkout.

## Knowledge Capture

**At the end of every conversation turn where research was performed or meaningful learnings
occurred, evaluate whether new information should be persisted.** Check:

- Did we discover API constraints, validation rules, or undocumented behavior? -> Add to
  `## modal-rs notes` in this file.
- Did we add or change a module, struct, or public API? -> Update notes and relevant docs.
- Did we learn something about Modal's API behavior (naming rules, secret handling, etc.)?
  -> Add a concise note.

If none of the above apply, no update is needed. Prefer concise, factual bullet points over
verbose prose.

Note: protobuf compilation is handled by `protoc-bin-vendored` in `crates/modal-rs/build.rs`,
so a system `protoc` on `PATH` is not required for standard builds.

## Security & configuration

Do not commit secrets.

Modal auth is resolved from `~/.modal.toml` (or `MODAL_CONFIG_PATH`) with profile selection
and environment overrides:

- `MODAL_CONFIG_PATH` overrides the config file path.
- `MODAL_PROFILE` selects a profile; otherwise the first profile with `active = true` is used
  (fallback: the first profile in the file).
- Environment variable overrides (highest precedence):
  - `MODAL_SERVER_URL`
  - `MODAL_TOKEN_ID`
  - `MODAL_TOKEN_SECRET`
  - `MODAL_ENVIRONMENT`
  - `MODAL_IMAGE_BUILDER_VERSION`
  - `MODAL_LOGLEVEL`
  - `MODAL_TASK_COMMAND_ROUTER_INSECURE`

Example `~/.modal.toml`:

```toml
[default]
token_id = "…"
token_secret = "…"
active = true
```

## Testing guidance

- Prefer unit tests colocated with modules via `#[cfg(test)] mod tests { ... }`.
- Keep tests deterministic and offline when possible.
- If integration tests requiring real Modal credentials are added, gate them behind an `ignored`
  test or a feature flag.
- If a feature adds a new integration point with Modal, agents are expected to add a matching
  ignored integration test and run the full integration suite for that area.
- For behavior that depends on real Modal execution, agents should still run an automated ignored
  integration test or a manual smoke test before claiming completion, then clean up all created
  resources.

## Protobuf & gRPC

- Protos live in `crates/modal-rs/src/*.proto`.
- `crates/modal-rs/build.rs` compiles protobuf into `OUT_DIR` at build time.
- Do not edit generated code; modify `.proto` files instead.

## Roadmap tracking

Track parity and follow-up work in `docs/product-specs/` and `docs/exec-plans/tech-debt-tracker.md`
with explicit status markers.

## modal-rs notes

- **Admin and workspace service surface**
  - `crates/modal-rs/src/auth.rs` wraps `AuthTokenGet`, `TokenFlowCreate`, `TokenFlowWait`, and `TokenInfoGet` with typed Rust structs (`TokenFlow`, `TokenInfo`, `ModalCredentials`) instead of exposing raw request/response protos.
  - `crates/modal-rs/src/domain.rs` wraps `DomainCreate`, `DomainList`, and `DomainCertificateVerify` with typed domain/DNS status structs.
  - `crates/modal-rs/src/workspace.rs` wraps `WorkspaceNameLookup` and collects the streamed `WorkspaceBillingReport` RPC into typed billing entries.
  - Current control-plane validation for `WorkspaceBillingReport` rejects empty `resolution` and start dates older than the start of the previous month; `modalrs billing report` should send a concrete resolution (default `d`) and bounded recent window.
- **Image and shared-storage surface**
  - `crates/modal-rs/src/image.rs` supports authenticated registry images through explicit constructors for static credentials, AWS ECR, and GCP Artifact Registry.
  - `crates/modal-rs/src/image.rs` now includes `Image::debian_slim`, `Image::from_registry_with_options`, `Image::add_python`, `Image::pip_install`, `Image::pip_install_from_requirements`, and copy-based `Image::add_local_file` / `Image::add_local_dir` helpers backed by `ImageContextFile`.
  - `crates/modal-rs/src/cloud_bucket_mount.rs` is a typed config wrapper over the protobuf `CloudBucketMount` message; keep validation local (`requester_pays` requires credentials, `key_prefix` must end in `/`).
  - `crates/modal-rs/src/mount.rs` owns explicit immutable mount objects and uploads files by checksum via `MountPutFile`.
  - `crates/modal-rs/src/network_file_system.rs` is the public Rust wrapper for the `SharedVolume*` protobuf family; keep product-facing naming aligned with `NetworkFileSystem`.
  - Blob-backed uploads/downloads shared by mounts and network file systems live in `crates/modal-rs/src/blob_transfer.rs`; use blob storage for payloads at or above 4 MiB.
- **Explicit tunnels**
  - `crates/modal-rs/src/tunnel.rs` owns `TunnelStart` / `TunnelStop` because those RPCs are global and do not take a sandbox ID.
  - `crates/modal-rs/src/sandbox.rs` remains the home for sandbox-scoped tunnel discovery (`SandboxGetTunnels`) and SSH helpers.
- **Function invocation (`Function.remote` / `Function.spawn`)**
  - Use the libmodal-style invocation flow (`FunctionMap` with `FUNCTION_CALL_TYPE_UNARY`) rather than the legacy `FunctionAsyncInvoke` path.
  - **Input encoding:** prefer `DATA_FORMAT_CBOR` when advertised in `FunctionHandleMetadata.supported_input_formats`; fall back to `DATA_FORMAT_PICKLE` when CBOR isn't supported.
  - **Large payloads:** if the encoded `(args, kwargs)` exceeds the inline limit (`FunctionHandleMetadata.max_object_size_bytes` when set; otherwise 2MiB), upload via `BlobCreate` and pass `args_blob_id` instead of inline bytes.
  - **Output decoding:** decode based on `FunctionGetOutputsItem.data_format` (CBOR vs Pickle).
  - `Function::map` / `Function::starmap` now provide ordered typed map semantics by composing existing unary spawn/get behavior, while `Function::spawn_map` / `Function::spawn_starmap` expose explicit async multi-input handles.
  - `FunctionCall` map helpers (`poll_next`, `next_output`, `get_all_unordered`, `get_all_ordered`) are additive wrappers over output retrieval; direct raw `Map*` RPCs remain intentionally unexposed.
  - **Why this matters:** mismatching Modal's expected invocation/serialization path can route calls through older compatibility plumbing that may fail before user code runs, surfacing runtime errors such as `grpc.experimental` being missing.
- **Function authoring lifecycle**
  - `crates/modal-rs/src/function_authoring.rs` owns typed builders/results for `FunctionPrecreate`, `FunctionCreate`, and `ClassCreate` (`FunctionPrecreateSpec`, `FunctionCreateSpec`, `ClassCreateSpec`).
  - `crates/modal-rs/src/function.rs` now exposes `FunctionService::deploy_prepared` plus typed prepared-deployment spec/result enums for the composed prepared-artifact deployment flow; the helper starts from already prepared `FunctionDefinition` payloads and does not package local Rust code.
  - `FunctionCreateSpec` supports sparse update mode (`with_existing_function_id(...)`) for update flows where image/serialized payload fields are intentionally inherited from an existing function.
- **Agent image `run_commands` + Dockerfile generation**
  - `crates/modal-rs/src/agent_images.rs` now exposes `get_agent_image_id(client, environment, kind)` as the non-building cached lookup path for CLI flows that must reuse the latest stored agent image ID instead of implicitly rebuilding.
  - `Image::run_commands` values are rendered into Dockerfile `RUN` lines; literal newlines in Rust command strings can split instructions and cause parse errors.
  - For shell snippets like `printf`, use escaped `\\n` sequences in Rust strings instead of literal `\n`.
- **Volume upload destination paths**
  - `VolumeUploadFile.path` must be a file path (for example `/auth.json`), not a directory marker (`.` or `/`), or uploads fail with errors like `path "/." is a directory`.
- **Volume lifecycle administrative helpers**
  - `crates/modal-rs/src/volume.rs` exposes commit, reload, and rename directly on `VolumeService`; `commit` maps `VolumeCommitResponse.skip_reload` into typed `VolumeCommitResult`, and `rename` returns an updated local `Volume` handle instead of exposing the raw protobuf response.
- **Sandbox tunnel metadata**
  - `crates/modal-rs/src/sandbox.rs` exposes tunnel metadata through `Sandbox::tunnels` / `SandboxService::tunnels` as a `HashMap<u32, SandboxTunnel>` keyed by container port; SSH command generation should use port `22` and the tunnel's unencrypted socket fields when present.
- **Advanced sandbox lifecycle**
  - `crates/modal-rs/src/sandbox.rs` now wraps `SandboxCreateConnectToken`, `SandboxGetResourceUsage`, `SandboxTagsGet`, `SandboxTagsSet`, `SandboxSnapshot*`, `SandboxRestore`, and task-router `TaskMountDirectory` / `TaskSnapshotDirectory` with typed Rust structs instead of exposing raw protobuf messages.
  - Checkpoint snapshot/restore requires `SandboxOptions::with_enable_snapshot(true)` at sandbox creation time; filesystem image snapshots do not need the checkpoint opt-in.
  - `SandboxRestoreRequest` preserves a tri-state name override (`unspecified`, explicit none, explicit string`) via `SandboxRestoreNameOverride`; do not collapse it to `Option<String>`.
  - `SandboxInfo` now preserves control-plane tags, regions, and requested `ResourceInfo` metadata in its public Rust mapping.
- **App lifecycle and environment management surface**
  - `crates/modal-rs/src/app.rs` now wraps control-plane app lifecycle RPCs with typed helpers for list, deploy, publish, deployment history, layout, object/tag reads and writes, stop, and rollback.
  - `AppService::get_objects` should default `only_class_function = true` to match newer Modal clients and avoid placeholder method functions in object listings.
  - `crates/modal-rs/src/environment.rs` now supports create, get-or-create, update, list, and delete; generated `EnvironmentUpdateRequest` string wrapper fields map to `Option<String>` in Rust, not `prost_types::StringValue`.
- **Container and cluster service surface**
  - `crates/modal-rs/src/container.rs` wraps `TaskList`, `ContainerExec`, `ContainerExecGetOutput`, `ContainerExecPutInput`, `ContainerExecWait`, and `ContainerStop` with typed `ContainerService` and `ContainerExecSession` APIs.
  - `ContainerService::resolve_task_id` accepts both `ta-...` and `sb-...` identifiers; sandbox IDs resolve through `SandboxGetTaskId`.
  - `crates/modal-rs/src/cluster.rs` exposes read-only `ClusterService::{list,get}` wrappers over `ClusterList` and `ClusterGet`.
- **Official CLI parity gaps**
  - The official Python CLI's `deploy`, `serve`, `run`, and function-spec-based `shell` commands import local Python modules/apps and rely on Python-side app/function definition, local entrypoint discovery, and hot-reload/runtime helpers. `crates/modal-rs/src/app.rs` exposes deploy/publish RPCs, but the crate still does not have a Rust-native authoring/packaging layer for those workflows.
  - `modal-labs/modal-client` `py/modal/cli/run.py` dynamically synthesizes CLI options from Python function signatures and type hints via `import_refs.py`; treat this as a Python-runtime behavior, not a protobuf parity item.
  - The Python `modal dashboard` command can request a workspace dashboard URL via `WorkspaceDashboardUrlGet`, but `crates/modal-rs/src/api.proto` currently has no `WorkspaceDashboardUrl*` RPC/messages; Rust CLI parity should rely on object-ID URLs or other documented fallbacks unless the proto surface expands.
  - Queue RPCs are now wrapped in `crates/modal-rs/src/queue.rs`, but higher-level CLI flows such as `modal launch` and other queue-backed orchestration helpers still depend on Python-side authoring/runtime layers that the Rust SDK does not yet expose.
  - Container/task management RPCs used by official `modal container` commands are now wrapped in `crates/modal-rs/src/container.rs` (`TaskList`, `ContainerExec`, `ContainerExecGetOutput`, `ContainerExecPutInput`, `ContainerExecWait`, `ContainerStop`) with typed `ContainerService` APIs and `ta-`/`sb-` target handling.
  - Cluster inspection RPCs are now wrapped in `crates/modal-rs/src/cluster.rs` (`ClusterList`, `ClusterGet`) as read-only `ClusterService` APIs; cluster create/stop/delete remains unavailable in the current proto surface.
  - `modal-labs/modal-client` still exposes hidden `cluster shell` interactive behavior; `modalrs` currently exposes hidden `cluster` with `list` and command-based `exec`, not an interactive shell attach path.
  - `crates/modal-rs/src/sandbox.rs` `SandboxOptions` now expose CPU/memory/GPU type plus cloud/region placement hints for shell/launch-style sandbox creation, but still do not cover the full Python `modal launch` resource matrix (for example cloud-specific presets and broader scheduler controls).
  - `crates/modal-rs/src/image.rs` supports registry images, `apt_install`, `run_commands`, `env`, `workdir`, and Docker exec-form entrypoints/commands, and now also covers `pip_install`, requirements-file install, and local file/directory copy embedding, but Python-style deferred mount-layer image composition and `pip_install_from_pyproject` parity remain unimplemented.
- **modalrs CLI command surface parity**
  - `crates/modalrs-cli/src/cli.rs` now includes `app rollback`, `app dashboard`, `dict`, `container`, `billing report`, and hidden `cluster` command families.
  - `crates/modalrs-cli/src/cli.rs` now includes `agent codex up|down|exec|stream|spawn|poll`; `up` creates sandboxes under the default app name `modalrs-agent`, tags managed sandboxes with stable `modalrs-agent-*` metadata, resolves the default Codex image through the cached `modal_rs::agent_images` lookup without building, uploads Codex auth from the caller’s local `$CODEX_HOME/auth.json` or `~/.codex/auth.json` into `/root/.codex/auth.json`, and auto-attaches the `github` secret when `--repo` bootstrap is requested.
 - `crates/modalrs-cli/src/ops/agent.rs` schedules `agpy-remote.init_repo_from_github` with `Function::spawn` during `agent codex up --repo ...` and returns after the background clone is accepted; the sandbox ID can be printed before checkout finishes inside the sandbox.
  - `crates/modalrs-cli/src/ops/agent.rs` treats `spawn` task ids as Modal function-call ids (`fc-...`), syncs Codex auth from the caller’s local machine into the target sandbox before `exec`/`stream`/`spawn`, and still uses deployed `agpy-remote` helpers for repo clone bootstrap and remote task execution.
  - `app dashboard` opens object-ID URLs (`https://modal.com/id/<app-id>`), with `--no-open` for automation-friendly URL printing.
  - `dict clear` / `dict delete` require explicit confirmation unless `--yes` is supplied.
  - `container` accepts both `ta-...` and `sb-...` identifiers for exec/log/stop flows through `ContainerService` task resolution.
- **modalrs CLI SSH helper**
  - `crates/modalrs-cli/src/cli.rs` `modalrs sandbox ssh <sandbox-id>` supports repeatable `--env-key`, optional `--identity-file`, and optional `--add-ssh-config`; it starts sandbox `sshd` through the SDK and prints an SSH command with `-o SendEnv=...` and `-i ...` when configured.
  - `crates/modalrs-cli/src/cli.rs` `modalrs sandbox tunnels <sandbox-id>` now bootstraps SSH first, prints the SSH command, then lists exposed tunnels; managed SSH config writing is enabled by default and can be disabled with `--no-add-ssh-config`.
  - `crates/modalrs-cli/src/cli.rs` `modalrs sandbox create` supports repeatable `--secret` names (resolved in the current Modal environment) plus optional repeatable `--pubkey`; providing pubkeys triggers SSH bootstrap and prints a connection command.
  - `crates/modalrs-cli/src/cli.rs` now has a top-level `modalrs shell` flow: attach by `sb-...`, attach by `ta-...` (task-to-sandbox resolution), or launch from `im-...` / recipe flags (`--from` or `--debian-slim` with optional `--apt-install` and `--run-command`).
  - Top-level shell attach mode rejects launch-only flags; launch mode supports `--secret`, `--volume NAME[:MOUNT_PATH]`, `--env`, `--workdir`, `--cpu-milli`, `--memory-mb`, `--gpu`, `--cloud`, `--region`, and `--add-local`.
  - `--add-local` files are staged through a temporary Volume mounted at `/modal/local` by default (override with `--local-mount-path`) and that temporary Volume is deleted after the shell session cleanup path runs.
  - `crates/modalrs-cli/src/ops/mod.rs` defaults SSH pubkey lookup (`~/.ssh/id_ed25519.pub`, `~/.ssh/id_rsa.pub`) only for `sandbox ssh`; `sandbox tunnels` does not force default pubkey resolution when no `--pubkey` is passed.
  - `crates/modalrs-cli/src/ops/ssh_config.rs` managed entries now support configurable `IdentityFile` and `SendEnv`; `modalrs sandbox list` reconciles stale managed entries against active sandbox IDs instead of only doing full cleanup when no sandboxes are active.
  - `modalrs sandbox terminate` accepts either a specific sandbox ID (`modalrs sandbox terminate sb-...`) or `--all` for bulk teardown; per-sandbox managed SSH config entries are removed during termination.
- **modalrs CLI image helper**
  - `crates/modalrs-cli/src/cli.rs` now exposes `modalrs image build` with Debian/registry/image-ID bases, optional `--add-python`, package installs, requirements-file installs, local file/directory copy, env/workdir/run directives, and `--force-build`.
  - `crates/modalrs-cli/src/ops/image.rs` owns the structured `ImageBuildRecipe` parser/executor path so image build wiring stays out of `ops/mod.rs`.
- **Classes and advanced function control**
  - `crates/modal-rs/src/cls.rs` wraps `ClassGet` plus `FunctionBindParams` so deployed classes can be looked up as `Cls` handles and instantiated into `ClsInstance` method `Function`s.
  - Class parameter binding currently supports `PARAM_SERIALIZATION_FORMAT_PROTO` with string/int/bool/bytes values and rejects the legacy pickle-serialized path.
  - `crates/modal-rs/src/function.rs` wraps `FunctionGetCurrentStats`, `FunctionUpdateSchedulingParams`, and `FunctionGetCallGraph` with typed Rust structs, and now also exposes high-level map/starmap helpers without exposing raw `Map*` orchestration RPCs directly.
- **Authoring metadata boundary**
  - `crates/modal-rs/src/authoring.rs` is the stable home for proto-backed authoring metadata (`Schedule`, `Cron`, `Period`, `Retries`, `SchedulerPlacement`) before any future Rust-native function/app builder exists.
  - Keep `SchedulerPlacement` limited to stable proto fields (`regions`, `nonpreemptible`); do not expose deprecated placement fields just because Python's experimental helper still accepts them.
  - `Retries` uses `std::time::Duration` publicly, but current validation should preserve the Python client's observed product bounds (`backoff_coefficient` `1.0..=10.0`, `initial_delay` up to `60s`, `max_delay` `1s..=60s`) and reject sub-millisecond delays because `FunctionRetryPolicy` only stores whole milliseconds.
- **Queue and proxy surface**
  - `crates/modal-rs/src/queue.rs` wraps `QueueGetOrCreate`, `QueueDelete`, `QueuePut`, `QueueGet`, `QueueLen`, `QueueClear`, `QueueList`, and `QueueNextItems` with typed `Queue` / `QueueService` APIs, including heartbeat-managed ephemeral queues.
  - Queue partition keys are UTF-8 byte strings limited to 1-64 bytes; the default partition is encoded as empty bytes and per-partition TTL defaults to 24 hours unless overridden in `QueuePutOptions`.
  - `crates/modal-rs/src/proxy.rs` currently exposes proxy lookup and listing only; keep `ProxyCreate`, `ProxyDelete`, `ProxyAddIp`, and `ProxyRemoveIp` unwrapped until Modal’s public product policy expands beyond the current Go/Python SDK surface.
- **Crates.io release automation**
  - `.github/workflows/publish-modal-rs.yml` publishes `modal-rs` automatically when a push to `main` changes `crates/modal-rs/Cargo.toml`'s version and that version is not already on crates.io.
  - The workflow depends on the repository secret `CARGO_REGISTRY_TOKEN`.
  - `scripts/modal-rs-version.sh` is the shared version reader used by the workflow; keep release checks based on the crate manifest version rather than commit messages or tags.
- **Python image parity constraints**
  - `modal-labs/modal-client` `py/modal/image.py` handles `Image.from_registry(..., add_python=...)` with builder-version-specific setup plus a standalone-Python mount; do not assume Rust `add_python` parity is a trivial Dockerfile string.
  - Python `Image.add_local_file()` / `add_local_dir()` default to deferred mount layers and only support later build steps when `copy=True`; Rust image parity work must decide explicitly between deferred mounts, copy-only semantics, or both.
- **Python CLI shell and storage parity**
  - `modal-labs/modal-client` `py/modal/cli/shell.py` supports three shell ref modes: attach to running `sb-` / `ta-` targets, launch from an `im-` image ID, or launch from a Python function ref; attach mode rejects image and resource flags.
  - `modal-labs/modal-client` `py/modal/cli/volume.py` exposes `create`, `list`, `ls`, `get`, `put`, `rm`, `cp`, `delete`, `rename`, and `dashboard`; `py/modal/cli/network_file_system.py` mirrors the file-operation subset under `nfs`.
- **modalrs CLI storage management parity**
  - `crates/modalrs-cli/src/cli.rs` now exposes volume lifecycle (`create`, `rename`, `delete`) in addition to existing content commands, a first-class `nfs` command family (`create`, `list`, `ls`, `get`, `put`, `rm`, `delete`), and `sandbox fs` commands (`ls`, `get`, `put`, `rm`, `mkdir`).
  - `modalrs volume create` should request `VolumeFsVersion::V2`; V1 volumes fail newer CLI content flows with errors like `volume operation requires VolumeFsVersion::V2`.
  - Shared local transfer logic lives in `crates/modalrs-cli/src/ops/files.rs`; keep recursive local upload discovery, overwrite guards, atomic file writes, and optional zip packaging centralized there so volume/NFS/sandbox commands stay aligned.
  - `modalrs ... get` supports `-` as a local destination for single-file stdout streaming; directory downloads require a local path and can be emitted either as a directory tree or zip archive via `--zip`.
- **Sandbox filesystem transfer limitations**
  - `crates/modal-rs/src/sandbox_filesystem.rs` now includes whole-file helpers (`read_file`, `write_file`, `copy_file_to_local`, `copy_local_file`), but `ls` still returns path strings only; recursive CLI downloads infer directories by probing `ls` and falling back to `read_file` for leaf files.

## Knowledge

- Ratatui 0.30 notes for TUI scaffolding: `.codex/knowledge/ratatui-0.30-notes.md`

## Specs & Automation

- SDK parity references and specs live under `docs/product-specs/` and `docs/references/`.
