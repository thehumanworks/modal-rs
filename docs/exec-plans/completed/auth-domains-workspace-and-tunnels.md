# Auth, Domains, Workspace, And Tunnels Parity

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this work lands, the Rust crate will expose the remaining account-level and workspace-level utilities that are currently missing: auth token flows, domain management, workspace lookups and billing reports, and explicit tunnel start/stop utilities where they belong in the public API. This fills the last major proto-facing administrative gap outside app authoring.

## Progress

- [x] (2026-03-07 12:09Z) Collected the auth, domain, workspace, and tunnel gap set from `api.proto`.
- [x] (2026-03-07 13:55Z) Confirmed the existing service-namespace pattern in `client.rs`, `app.rs`, `environment.rs`, and `sandbox.rs`, then chose additive `auth.rs`, `domain.rs`, `workspace.rs`, and `tunnel.rs` modules.
- [x] (2026-03-07 14:02Z) Added typed auth/token-flow, domain, workspace, and explicit tunnel service wrappers plus focused unit tests and `ModalClient`/`lib.rs` exports.
- [x] (2026-03-07 14:06Z) Ran `cargo fmt --all`, `cargo clippy -p modal-rs -- -D warnings`, `cargo test -p modal-rs`, and `cargo build -p modal-rs --release` successfully.
- [x] (2026-03-07 14:06Z) Updated architecture/product surface docs and durable AGENTS notes for the new public API placement.

## Surprises & Discoveries

- Observation: `modal-go` includes an auth token manager abstraction even though the Rust crate currently stops at static config loading.
  Evidence: `modal-labs/modal-client` `go/auth_token_manager.go`.
- Observation: The proto surface includes user-facing token flow, token info, domain, workspace, and tunnel RPCs that are not wrapped anywhere in the Rust crate.
  Evidence: `crates/modal-rs/src/api.proto`.
- Observation: Rust already has ad hoc tunnel behavior inside `sandbox.rs` for SSH and published ports, but no direct wrapper for the explicit tunnel service.
  Evidence: `crates/modal-rs/src/sandbox.rs` and `api.proto` `TunnelStart` / `TunnelStop`.
- Observation: `WorkspaceNameLookupResponse.workspace_name` is marked deprecated at the proto level, so mapping it directly triggers warnings without an explicit narrow allow.
  Evidence: `crates/modal-rs/src/api.proto` `WorkspaceNameLookupResponse` and `cargo clippy -p modal-rs -- -D warnings`.

## Decision Log

- Decision: Group these utilities into one plan because they are all account-level or workspace-level administrative surfaces rather than workload objects.
  Rationale: They share little with queue, sandbox, or storage object models and would otherwise leave several tiny plans.
  Date/Author: 2026-03-07 / Codex
- Decision: Defer any browser- or CLI-specific auth UX; expose typed Rust API only.
  Rationale: The goal is crate parity, not a separate interactive auth tool.
  Date/Author: 2026-03-07 / Codex
- Decision: Add a dedicated `crates/modal-rs/src/tunnel.rs` / `TunnelService` surface instead of extending `SandboxService` with `TunnelStart` / `TunnelStop`.
  Rationale: The explicit tunnel RPCs are global and their requests contain only a port plus tunnel settings, not a sandbox identifier, so placing them under `SandboxService` would imply a false sandbox-scoped contract.
  Date/Author: 2026-03-07 / Codex
- Decision: Collect `WorkspaceBillingReport` into `Vec<WorkspaceBillingReportEntry>` instead of exposing the raw tonic stream.
  Rationale: The plan requires typed Rust-facing helpers rather than raw generated response streams, and a collected vector covers the parity surface with simpler offline tests.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: the crate connected with static credentials and environment overrides, but it could not drive token flows, domain management, or workspace reports, and it had no wrapper for explicit tunnel lifecycle RPCs.

Final state: `ModalClient` now exposes typed `AuthService`, `DomainService`, `WorkspaceService`, and `TunnelService` namespaces. Auth covers `AuthTokenGet`, token-flow create/wait, and token introspection; domain management covers create/list/certificate verification; workspace utilities cover lookup plus collected billing-report results; and explicit tunnel start/stop live in their own module while sandbox tunnel discovery remains in `sandbox.rs`.

Lessons learned: the proto surface around workspace naming is already mid-migration toward `username`, so the Rust mapping keeps `workspace_name` optional and explicitly documents the deprecation. The tunnel split was justified by direct proto evidence rather than aesthetic preference.

## Context and Orientation

`crates/modal-rs/src/client.rs` currently owns connection setup and auth metadata injection. New account-level services can either live as new modules with service namespaces or as helper structs reachable from `ModalClient`. The relevant proto families are `AuthTokenGet`, `TokenFlowCreate`, `TokenFlowWait`, `TokenInfoGet`, `DomainCreate`, `DomainList`, `DomainCertificateVerify`, `WorkspaceNameLookup`, `WorkspaceBillingReport`, `TunnelStart`, and `TunnelStop`.

In this plan, a “token flow” means the server-driven exchange that yields API credentials or session tokens, a “domain” means a custom-domain record associated with Modal workloads, and “workspace utilities” means account-scoped lookups or reports rather than workload execution.

## Plan of Work

Add new modules for token/auth flow, domain management, and workspace utilities, using the existing service-namespace pattern. Decide whether tunnel start/stop belongs with those modules or as an additive extension of `sandbox.rs`, and record that decision before implementing the public API.

Expose only typed Rust abstractions, not raw generated request structs. Add unit tests for response mapping and any streaming workspace-report handling. Update `lib.rs`, `client.rs`, and `docs/product-specs/modal-rs-surface.md`.

## Concrete Steps

Run from repository root `/Users/mish/sandboxes/modal-rs`.

    rg -n 'AuthTokenGet|TokenFlowCreate|TokenFlowWait|TokenInfoGet|DomainCreate|DomainList|DomainCertificateVerify|WorkspaceBillingReport|WorkspaceNameLookup|TunnelStart|TunnelStop' crates/modal-rs/src/api.proto
    sed -n '1,220p' crates/modal-rs/src/client.rs

If parity behavior needs confirmation from Go:

    wit rg '^func \\([^)]+\\) [A-Z][A-Za-z0-9_]+' modal-labs/modal-client -g 'go/auth_token_manager.go'

After implementation:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release

Observed completion run from `/Users/mish/sandboxes/modal-rs`:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release

## Validation and Acceptance

Acceptance is met when a Rust user can:

- Start and wait on token flows or inspect token info through typed methods.
- List or create domains and verify certificate status where supported.
- Query workspace name or billing data.
- Start or stop explicit tunnels if the final design exposes them.

Tests must cover streaming or polling behavior where applicable and preserve the crate’s green standard quality gates.

Validation completed in this run:

- `cargo clippy -p modal-rs -- -D warnings` completed successfully after a single fix batch.
- `cargo test -p modal-rs` passed with 119 unit tests and 6 doctests.
- `cargo build -p modal-rs --release` completed successfully.

## Idempotence and Recovery

This work is additive and can be landed domain by domain inside the plan. If tunnel start/stop clearly belongs in `sandbox.rs`, move only that piece there and keep the rest of the plan intact. If any RPC proves effectively internal or unstable, record the exclusion in `Decision Log` and leave it out of the public API instead of inventing an unsupported abstraction.

## Artifacts and Notes

    Proto families in scope:
    - auth/token: AuthTokenGet, TokenFlowCreate, TokenFlowWait, TokenInfoGet
    - domains: DomainCreate, DomainList, DomainCertificateVerify
    - workspace: WorkspaceNameLookup, WorkspaceBillingReport
    - tunnels: TunnelStart, TunnelStop

    Verification snapshot:
    - `cargo clippy -p modal-rs -- -D warnings` -> success
    - `cargo test -p modal-rs` -> `test result: ok. 119 passed; 0 failed; 0 ignored; ...`
    - `cargo test -p modal-rs` doctests -> `test result: ok. 6 passed; 0 failed; ...`
    - `cargo build -p modal-rs --release` -> `Finished release profile [optimized] target(s) ...`

## Interfaces and Dependencies

Expected files and surfaces:

- `crates/modal-rs/src/client.rs`
- `crates/modal-rs/src/auth.rs`
- `crates/modal-rs/src/domain.rs`
- `crates/modal-rs/src/workspace.rs`
- `crates/modal-rs/src/tunnel.rs`
- `crates/modal-rs/src/lib.rs`
- `docs/product-specs/modal-rs-surface.md`

The final public API should keep auth and workspace concerns separate from workload object types while still being reachable from `ModalClient`.

Implemented public surfaces:

- `ModalClient::auth() -> AuthService<'_>`
- `ModalClient::domains()` / `ModalClient::domain() -> DomainService<'_>`
- `ModalClient::workspaces()` / `ModalClient::workspace() -> WorkspaceService<'_>`
- `ModalClient::tunnels()` / `ModalClient::tunnel() -> TunnelService<'_>`
- `AuthService::{auth_token, create_token_flow, wait_token_flow, token_info}`
- `DomainService::{create, list, verify_certificate}`
- `WorkspaceService::{lookup, billing_report}`
- `TunnelService::{start, stop}`

Change note: 2026-03-07 update adds the typed admin/workspace/tunnel service surface, records the tunnel-module placement decision, and captures the successful verification commands and outcomes.
