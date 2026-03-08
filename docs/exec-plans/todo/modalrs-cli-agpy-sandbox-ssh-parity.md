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
- [x] (2026-03-08 19:42Z) Extended sandbox create flow to accept repeatable `--secret`, optional `--pubkey`, optional `--env-key`, and optional `--identity-file`, with SSH bootstrap when pubkeys are provided.
- [x] (2026-03-08 19:42Z) Extended tunnel/SSH flows to support `SendEnv` keys and optional identity-file selection, with default identity fallback to `~/.ssh/id_ed25519` when present.
- [x] (2026-03-08 19:42Z) Updated managed SSH config rendering and upsert logic to support `SendEnv` and configurable `IdentityFile`, plus managed-entry discovery for stale cleanup.
- [x] (2026-03-08 19:42Z) Added richer sandbox termination surface (`modalrs sandbox terminate --all` or specific sandbox ID) and synchronized SSH config cleanup in list/terminate flows.
- [x] (2026-03-08 19:42Z) Expanded unit tests and added a second ignored live integration test for create+secret+tunnel-sendenv behavior.
- [x] (2026-03-08 19:42Z) Ran full verification for `modalrs-cli` and `modal-rs`.
- [x] (2026-03-08 19:42Z) Ran both ignored live integration tests successfully with explicit fixture env vars set for app/secret/image inputs.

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
- Observation: Safe stale-entry reconciliation required managed-block discovery from `~/.ssh/config` instead of blanket cleanup when active sandboxes still exist.
  Evidence: Added `list_managed_modal_sandbox_ids()` in `crates/modalrs-cli/src/ops/ssh_config.rs` and wired it in `run_sandbox_command` list path.
- Observation: The first live test assertion needed to tolerate the new SSH command shape that includes default `-i ~/.ssh/id_ed25519`.
  Evidence: `sandbox_ssh_subcommand_starts_tunnel_and_cleans_up` in `crates/modalrs-cli/tests/sandbox_ssh_live.rs` now validates `ssh ` prefix plus `root@` and `-p` instead of requiring `ssh root@` at the start.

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

Completed state: `modalrs` now supports create-time secret attachment, optional SSH bootstrap from pubkey sources, tunnel/ssh env-forwarding and identity-file options, and managed SSH config entries that include `SendEnv` and configurable `IdentityFile`. Listing now reconciles stale managed entries against active sandboxes, and termination supports both specific sandbox IDs and `--all`.

Intentional differences from agpy:

- `modalrs sandbox tunnels` uses explicit CLI `--env-key` input and does not auto-discover project `.env*` keys.
- Tunnels bootstrap SSH without forcing default pubkey discovery; explicit `--pubkey` is optional and default key fallback remains on `sandbox ssh`.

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

Implementation snapshot:

    Landed behavior:
    - `modalrs sandbox create` accepts `--secret`, `--pubkey`, `--env-key`, and `--identity-file`.
    - `modalrs sandbox tunnels` now bootstraps SSH, prints an SSH command, supports `--env-key`/`--identity-file`, and writes SSH config by default (disable with `--no-add-ssh-config`).
    - `modalrs sandbox ssh` now supports `--env-key` and `--identity-file`.
    - `modalrs sandbox terminate` supports positional sandbox ID and `--all`.
    - Managed SSH config entries now support `IdentityFile` and `SendEnv`.
    - List path removes stale managed SSH blocks instead of only cleaning all blocks when zero active sandboxes exist.

Verification commands run successfully:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release
    cargo clippy -p modalrs-cli -- -D warnings
    cargo test -p modalrs-cli
    cargo build -p modalrs-cli --release

Ignored live validation commands run with explicit fixture env vars:

    MODALRS_CLI_SSH_TEST_APP=modalrs MODALRS_CLI_SSH_TEST_SECRET=github MODALRS_CLI_SSH_TEST_IMAGE_ID=im-1acmWNBnZuWmHwtmMhE1iS cargo test -p modalrs-cli sandbox_ssh_subcommand_starts_tunnel_and_cleans_up -- --ignored --exact
    MODALRS_CLI_SSH_TEST_APP=modalrs MODALRS_CLI_SSH_TEST_SECRET=github MODALRS_CLI_SSH_TEST_IMAGE_ID=im-1acmWNBnZuWmHwtmMhE1iS cargo test -p modalrs-cli sandbox_create_with_secret_and_tunnels_sendenv_output -- --ignored --exact

Observed live result:

- both tests passed (`ok`)
- resources created: one sandbox per test run
- cleanup result: each test terminated its sandbox via `modalrs sandbox terminate` in its cleanup path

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

Change note (2026-03-08): Updated after running live validation with explicit fixture env vars; both ignored integration tests now pass and cleanup outcomes are recorded.
