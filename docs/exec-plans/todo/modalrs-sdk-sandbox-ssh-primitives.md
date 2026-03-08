# modal-rs SDK Sandbox And SSH Primitives For agpy-Style CLI Workflows

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

The goal is to verify and, only where necessary, extend `crates/modal-rs` so `modalrs-cli` can provide agpy-like sandbox lifecycle and SSH bootstrap behavior without introducing agent-specific abstractions. After this plan is complete, the SDK surface must clearly support these harness-agnostic capabilities: creating a sandbox from a specific image ID, attaching secrets, installing SSH public keys, starting `sshd`, and enabling SSH environment forwarding in a generic way.

This plan is intentionally critical rather than feature-expansive: it should avoid SDK churn when the existing API is already sufficient, and add only the smallest additive SDK primitives needed by the CLI plan.

## Progress

- [x] (2026-03-08 16:35Z) Compared `agpy` sandbox and SSH behavior (`src/agpy/cli.py`, `src/agpy/sandbox.py`, `src/agpy/ssh.py`) with current `modal-rs` SDK surface (`crates/modal-rs/src/sandbox.rs`).
- [x] (2026-03-08 16:35Z) Confirmed baseline feasibility: SDK already supports sandbox create from image ID, secret attachment, public-key ingestion from file/URL, and SSH tunnel startup.
- [x] (2026-03-08 19:42Z) Documented the capability update in `docs/product-specs/modal-rs-surface.md` so CLI parity work has a stable SDK reference.
- [x] (2026-03-08 19:42Z) Implemented the only required SDK delta: additive `SandboxSshOptions::with_accept_env_keys(...)` with `with_secret_keys(...)` preserved as a compatibility alias.
- [x] (2026-03-08 19:42Z) Added SDK unit-test coverage for the new builder.
- [x] (2026-03-08 19:42Z) Ran `cargo fmt --all`, `cargo clippy -p modal-rs -- -D warnings`, `cargo test -p modal-rs`, and `cargo build -p modal-rs --release`.

## Surprises & Discoveries

- Observation: The SDK already exposes the core primitives needed for the requested workflows; there is no hard blocker that forces large SDK work before CLI changes.
  Evidence: `SandboxOptions::with_secrets`, `SandboxSshOptions::with_public_key_sources`, and `Sandbox::start_ssh_tunnel` in `crates/modal-rs/src/sandbox.rs`.
- Observation: SSH env-forwarding support is present but semantically named for secrets (`with_secret_keys`), while the requested CLI behavior is generic env forwarding.
  Evidence: `SandboxSshOptions.secret_keys`, `with_secret_keys`, and `build_sshd_start_script` writing `AcceptEnv` in `crates/modal-rs/src/sandbox.rs`.
- Observation: The SDK intentionally does not model client-side SSH config concerns (identity file path, OpenSSH config block management); this belongs in CLI ops.
  Evidence: `SandboxSshInfo` only includes `host` and `port` in `crates/modal-rs/src/sandbox.rs`.
- Observation: SSH success still depends on image/runtime prerequisites (port 22 exposure and `sshd` binaries), so live validation remains mandatory even when unit tests pass.
  Evidence: runtime script path usage (`/usr/sbin/sshd`) and tunnel lookup in `sandbox_start_ssh_tunnel_inner`.
- Observation: The additive env-forwarding rename can be delivered without API churn by forwarding the old method to the new builder.
  Evidence: `SandboxSshOptions::with_secret_keys(...)` now delegates to `with_accept_env_keys(...)` in `crates/modal-rs/src/sandbox.rs`.

## Decision Log

- Decision: Treat SDK changes as conditional and additive; do not redesign sandbox APIs to mirror agpy’s agent-specific control plane.
  Rationale: User guidance requires AI harness agnosticism and existing SDK coverage is already strong.
  Date/Author: 2026-03-08 / Codex
- Decision: If any SDK change is made for env forwarding, prefer neutral naming (for example `with_accept_env_keys`) while keeping compatibility with `with_secret_keys`.
  Rationale: The CLI requirement is generic env forwarding, not secret-only forwarding.
  Date/Author: 2026-03-08 / Codex
- Decision: Keep SSH config entry rendering (IdentityFile, SendEnv flags, managed block lifecycle) out of `modal-rs` SDK.
  Rationale: Those concerns are OpenSSH client UX concerns and belong to `modalrs-cli` ops.
  Date/Author: 2026-03-08 / Codex

## Outcomes & Retrospective

Initial state: the SDK already had substantial sandbox/SSH coverage, but parity assumptions with agpy had not been validated for harness-agnostic CLI behavior.

Completed state: this resolved as a small additive API outcome. The SDK now has neutral SSH env-forwarding naming (`with_accept_env_keys`) while preserving compatibility (`with_secret_keys`), and the public-surface docs were updated accordingly. No agent-specific abstractions were introduced.

## Context and Orientation

Relevant SDK code is concentrated in `crates/modal-rs/src/sandbox.rs`:

- `SandboxOptions`: create-time knobs (ports, env, secrets, workdir, timeout).
- `SandboxSshOptions`: SSH bootstrap options, including pubkey loading and env key handling.
- `Sandbox::start_ssh_tunnel` and service equivalents: writes authorized keys, starts `sshd`, then resolves tunnel host/port.
- `build_sshd_start_script`: emits `AcceptEnv` and profile exports.

In this plan, “env forwarding” means OpenSSH client `SendEnv` plus server `AcceptEnv`, so selected local env vars can cross the SSH boundary. This is distinct from Modal secret injection, which happens at sandbox creation/exec through secret IDs.

## Plan of Work

Start by writing a short capability matrix in docs that maps each requested behavior to existing SDK APIs and marks whether code changes are required. This avoids speculative SDK edits.

If the matrix shows naming/semantics confusion around SSH env forwarding, add one additive API method on `SandboxSshOptions` with neutral wording, and route the existing method through it so there is no behavior break. Keep the implementation in `crates/modal-rs/src/sandbox.rs`; do not create new modules for this scope.

If CLI implementation reveals repeated secret-name resolution boilerplate that cannot be kept local cleanly, consider one small helper in `secret.rs` or `sandbox.rs`. Only do this if duplication is materially harmful; otherwise keep secret resolution in CLI ops.

Finish by updating docs and AGENTS notes to capture the final SDK contract and by running full crate verification plus the tightest meaningful live validation for SSH behavior.

## Concrete Steps

Run from `/Users/mish/sandboxes/modal-rs`.

Discovery and proof commands:

    rg -n "with_secrets|with_public_key_sources|with_secret_keys|start_ssh_tunnel|AcceptEnv" crates/modal-rs/src/sandbox.rs
    sed -n '340,520p' crates/modal-rs/src/sandbox.rs
    sed -n '2120,2335p' crates/modal-rs/src/sandbox.rs
    sed -n '2948,3028p' crates/modal-rs/src/sandbox.rs

If additive SDK edits are needed:

    rg -n "SandboxSshOptions|build_sshd_start_script" crates/modal-rs/src/sandbox.rs
    cargo test -p modal-rs sandbox::tests::build_sshd_start_script_includes_secret_keys

Repository verification:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release

Live integration validation (only if runtime behavior changes):

    cargo test -p modal-rs sandbox_ssh -- --ignored

Expected live behavior: test starts a sandbox with port 22 exposed, applies SSH options, confirms tunnel info resolves (`sb-` sandbox plus host/port), and then terminates all created resources.

## Validation and Acceptance

Acceptance is met when all requested SDK capabilities are either:

1) demonstrably already available with existing APIs, or
2) delivered via additive SDK updates with passing verification.

At least one live validation path must exercise real SSH bootstrap behavior on Modal if SDK runtime behavior changed. Final report for that validation must include: automated/manual mode, command(s), observed result, created resources, and cleanup result.

## Idempotence and Recovery

All SDK edits in this plan must be additive and backward compatible with existing call sites. If an attempted rename causes churn, keep the old method and implement the new method as an alias.

If live validation fails after creating sandboxes, terminate by sandbox ID immediately and record IDs in the plan before retrying.

If the plan concludes no SDK edits are necessary, update `Progress`, `Outcomes & Retrospective`, and the change note explicitly to prevent future rework.

## Artifacts and Notes

Implementation snapshot:

    SDK change landed:
    - `SandboxSshOptions::with_accept_env_keys(keys: Vec<String>)`
    - `SandboxSshOptions::with_secret_keys(...)` now aliases to `with_accept_env_keys(...)`
    - Unit test: `sandbox::tests::sandbox_ssh_options_accept_env_builder_sets_keys`

    Documentation change landed:
    - `docs/product-specs/modal-rs-surface.md` now records the neutral SSH env-forwarding builder.

Verification commands run successfully:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release

## Interfaces and Dependencies

Primary dependencies:

- `crates/modal-rs/src/sandbox.rs`
- `crates/modal-rs/src/secret.rs`
- `crates/modal-rs/src/lib.rs`
- `docs/product-specs/modal-rs-surface.md`

If SDK changes are required, the final public surface should include an additive env-forwarding builder on `SandboxSshOptions`, for example:

    pub fn with_accept_env_keys(self, keys: Vec<String>) -> Self

and preserve existing behavior of:

    pub fn with_secret_keys(self, keys: Vec<String>) -> Self

No agent-specific types, terms, or defaults should be introduced into `modal-rs` as part of this plan.

Change note (2026-03-08): Updated after implementation to record the additive SDK env-forwarding builder, compatibility alias strategy, docs update, and successful modal-rs verification results.
