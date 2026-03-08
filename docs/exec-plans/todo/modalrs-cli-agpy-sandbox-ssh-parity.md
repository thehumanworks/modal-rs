# modalrs CLI agpy-Style Sandbox Lifecycle And SSH Config Workflows

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this plan lands, `modalrs` should support the practical sandbox workflows that make `agpy` useful, but in a harness-agnostic way: create a sandbox from a chosen image ID with secrets and SSH key material, list active sandboxes, delete targeted or all sandboxes, and bootstrap SSH/tunnel access while managing `~/.ssh/config` entries and forwarded env vars.

The outcome is not to copy agpy’s agent-runtime abstractions (`codex/claude/cursor` control plane, Modal Dict metadata, repo bootstrap), but to provide reusable primitives that any user or harness can compose.

## Progress

- [x] (2026-03-08 16:35Z) Reviewed agpy behavior for `up`, `list`, `down sandbox`, and `tunnels` including SSH config management defaults.
- [x] (2026-03-08 16:35Z) Reviewed current `modalrs` command surface and ops implementations for sandbox create/list/terminate/tunnels/ssh.
- [x] (2026-03-08 16:35Z) Established feasibility: existing SDK can already support required behavior; most remaining work is in `modalrs-cli` flags, ops wiring, and SSH config rendering.
- [ ] Extend sandbox create flow to accept secret names and optional SSH bootstrap inputs.
- [ ] Extend tunnel/SSH flows to support SendEnv keys and optional identity-file selection (default `~/.ssh/id_ed25519` when present).
- [ ] Update managed SSH config handling so tunnel setup can upsert entries with SendEnv/IdentityFile and listing/deletion keep entries synchronized.
- [ ] Add richer sandbox deletion surface (`--id` and `--all`) and ensure managed SSH config cleanup tracks deleted sandboxes.
- [ ] Add/expand unit tests and ignored live integration tests for create/list/delete/tunnel+ssh-config behavior.
- [ ] Run full verification for `modalrs-cli` and `modal-rs`, then run tight live validation with resource cleanup.

## Surprises & Discoveries

- Observation: `modalrs sandbox create` already requires `--image-id`, but does not yet expose secret attachment or SSH bootstrap inputs.
  Evidence: `SandboxCreateArgs` in `crates/modalrs-cli/src/cli.rs` and `ops::create_sandbox` in `crates/modalrs-cli/src/ops/mod.rs`.
- Observation: `modalrs sandbox ssh` can add a managed SSH config block, but the block hardcodes `IdentityFile ~/.ssh/id_ed25519` and has no `SendEnv` support.
  Evidence: `render_modal_entry` in `crates/modalrs-cli/src/ops/ssh_config.rs`.
- Observation: `modalrs sandbox tunnels` currently only lists exposed sockets and does not bootstrap SSH/config like `agpy tunnels`.
  Evidence: `SandboxSubcommand::Tunnels` handler and `ops::sandbox_tunnels` call path in `crates/modalrs-cli/src/cli.rs`.
- Observation: Stale SSH config cleanup in `modalrs` is coarse-grained (`remove all when no active sandboxes`) while agpy does targeted cleanup using managed metadata.
  Evidence: `run_sandbox_command` list branch in `crates/modalrs-cli/src/cli.rs` and metadata-backed cleanup in `agpy/src/agpy/ssh.py`.
- Observation: Existing live test infrastructure already covers SSH start and cleanup, and can be extended rather than rebuilt.
  Evidence: `crates/modalrs-cli/tests/sandbox_ssh_live.rs`.

## Decision Log

- Decision: Keep the parity scope to sandbox lifecycle + SSH/tunnel ergonomics; do not add agpy’s agent runtime/task orchestration abstractions.
  Rationale: User requested harness-agnostic primitives and this repository already has separate parity plans for broader CLI surfaces.
  Date/Author: 2026-03-08 / Codex
- Decision: Add explicit CLI flags for forwarded env keys and identity file path rather than implicitly scanning project `.env*` files.
  Rationale: Predictable and harness-agnostic behavior is safer than repository-coupled heuristics.
  Date/Author: 2026-03-08 / Codex
- Decision: Keep managed SSH config behavior under explicit opt-in/opt-out flags and document defaults per command.
  Rationale: Updating user SSH config is side-effectful and should remain transparent.
  Date/Author: 2026-03-08 / Codex
- Decision: Implement deletion semantics compatible with both single-ID and bulk cleanup so SSH config state remains accurate after termination.
  Rationale: agpy-like usability depends on not leaving stale managed entries.
  Date/Author: 2026-03-08 / Codex

## Outcomes & Retrospective

Initial state: `modalrs` already supports sandbox create/list/terminate/tunnels/ssh at a low level, but misses key agpy-like workflow ergonomics around secrets-on-create, tunnel-time SSH config setup, and env-forwarding customization.

Target state: `modalrs` users can run one coherent sandbox lifecycle workflow with explicit flags for image ID, secrets, SSH keys, SendEnv keys, and SSH config identity handling, while stale managed SSH entries are cleaned up reliably during list/delete paths.

Completion retrospective should report which agpy workflow behaviors were matched exactly, which were intentionally different, and why.

## Context and Orientation

Primary implementation files:

- `crates/modalrs-cli/src/cli.rs`: clap definitions and command dispatch.
- `crates/modalrs-cli/src/ops/mod.rs`: Modal-facing sandbox and SSH operations.
- `crates/modalrs-cli/src/ops/ssh_config.rs`: managed `~/.ssh/config` block rendering/upsert/remove.
- `crates/modalrs-cli/tests/`: parser, ops, and live SSH integration tests.

SDK dependency points:

- `crates/modal-rs/src/sandbox.rs`: `SandboxOptions`, `SandboxSshOptions`, `Sandbox::start_ssh_tunnel`, `Sandbox::tunnels`.
- `crates/modal-rs/src/secret.rs`: resolving named secrets for create-time attachment.

In this plan, “managed SSH config entry” means a block bracketed by CLI-owned markers in `~/.ssh/config` so it can be safely updated and removed without touching user-authored entries.

## Plan of Work

First, adjust the sandbox command surface in `cli.rs` to add the missing create/tunnel/ssh arguments:

- create-time secret names (repeatable)
- optional public key source(s) for immediate SSH bootstrap
- optional forwarded env keys (repeatable)
- optional identity file path for SSH config/command rendering
- explicit flags for writing managed SSH config during tunnel/ssh flows

Second, update `ops/mod.rs` so sandbox creation can resolve and attach named secrets, and optionally bootstrap SSH immediately after create when requested. Keep this implementation service-oriented: create sandbox, optionally start SSH tunnel, then return structured data for output formatting.

Third, extend `ops/ssh_config.rs` to support per-entry `IdentityFile` and `SendEnv` lines. Maintain idempotent upsert semantics and marker-based removals. Add helper(s) to enumerate managed sandbox IDs so list/delete paths can prune stale entries without removing user-owned config.

Fourth, make list/delete flows manage SSH config predictably:

- list should reconcile managed entries against live sandbox IDs
- single delete should remove only that sandbox’s block
- bulk delete should remove all targeted managed blocks

Finally, add tests and run verification, including live integration tests that create and clean up real Modal resources.

## Concrete Steps

Run from `/Users/mish/sandboxes/modal-rs`.

Inspect and edit command surface:

    sed -n '1,260p' crates/modalrs-cli/src/cli.rs
    sed -n '513,640p' crates/modalrs-cli/src/cli.rs

Update sandbox ops and SSH config helpers:

    sed -n '200,420p' crates/modalrs-cli/src/ops/mod.rs
    sed -n '1,280p' crates/modalrs-cli/src/ops/ssh_config.rs

Targeted tests during implementation:

    cargo test -p modalrs-cli parses_sandbox_ssh_command -- --exact
    cargo test -p modalrs-cli format_ssh_connection_command_matches_cli_output_shape -- --exact
    cargo test -p modalrs-cli upsert_modal_entry_appends_required_ssh_fields -- --exact

Full verification sweep:

    cargo fmt --all
    cargo clippy -p modalrs-cli -- -D warnings
    cargo test -p modalrs-cli
    cargo build -p modalrs-cli --release
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release

Live validation (ignored integration tests):

    cargo test -p modalrs-cli sandbox_ssh_subcommand_starts_tunnel_and_cleans_up -- --ignored --exact

Add and run a second ignored live test for this plan that verifies:

- sandbox create with secret names and SSH key source works,
- tunnel flow can write/update managed SSH config with SendEnv and IdentityFile,
- terminate/list cleanup removes only the expected managed entries.

## Validation and Acceptance

Acceptance is met when a user can do all of the following with `modalrs`:

1. Create a sandbox with a specific image ID and attach named secrets from Modal.
2. Provide a public key path/URL and successfully bootstrap SSH access.
3. Set forwarded env keys for SSH (`SendEnv`) via CLI flags.
4. Optionally set an identity file path; if omitted, default to `~/.ssh/id_ed25519` when that file exists.
5. Ask for tunnel info and optionally upsert a managed SSH config entry in the same flow.
6. List and delete sandboxes without leaving stale managed SSH config blocks.

The final implementation report must include automated/manual validation mode, commands run, observed results, resources created, and cleanup result.

## Idempotence and Recovery

Managed SSH config writes must be idempotent: repeated upserts for the same sandbox replace the managed block in-place instead of appending duplicates.

Bulk cleanup must only remove CLI-managed blocks and must never delete user-authored SSH entries.

If live validation fails after sandbox creation, terminate sandboxes immediately by ID and then run managed-entry cleanup before retrying.

## Artifacts and Notes

Feasibility summary from current code:

    Already present:
    - sandbox create/list/terminate/tunnels/ssh commands
    - SSH public-key loading defaults (`~/.ssh/id_ed25519.pub`, `~/.ssh/id_rsa.pub`)
    - managed SSH config block markers and cleanup helpers

    Missing for agpy-like workflow:
    - create-time secret flags in CLI sandbox create
    - tunnel-time SSH bootstrap + config upsert behavior
    - SendEnv and configurable IdentityFile in managed SSH entries
    - targeted stale-entry reconciliation during list/delete workflows

No implementation edits have been made yet under this plan.

## Interfaces and Dependencies

Primary interfaces to implement or extend:

- `crates/modalrs-cli/src/cli.rs`
  - `SandboxCreateArgs`: add secret and optional SSH bootstrap fields.
  - `SandboxTunnelsArgs` and/or `SshArgs`: add forwarded env keys, identity file, and config-write toggles as needed.
- `crates/modalrs-cli/src/ops/mod.rs`
  - `SandboxCreateInput`: carry new create-time secret/SSH fields.
  - `SandboxSshInput`: carry forwarded env keys and identity-file preference.
  - New helper(s) for resolving named secrets from environment-scoped Modal config.
- `crates/modalrs-cli/src/ops/ssh_config.rs`
  - Extend render/upsert to include optional `SendEnv` and `IdentityFile` fields.
  - Add helper(s) to enumerate managed sandbox IDs for stale-entry reconciliation.

Required dependencies remain inside the current workspace (`modal-rs`, `modalrs-cli`, and existing test harness). No agpy runtime or metadata abstractions should be imported.

Change note (2026-03-08): Initial ExecPlan created after side-by-side behavior review of agpy and modalrs sandbox/SSH paths, with explicit harness-agnostic scope boundaries.
