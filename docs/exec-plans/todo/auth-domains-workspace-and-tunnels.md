# Auth, Domains, Workspace, And Tunnels Parity

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this work lands, the Rust crate will expose the remaining account-level and workspace-level utilities that are currently missing: auth token flows, domain management, workspace lookups and billing reports, and explicit tunnel start/stop utilities where they belong in the public API. This fills the last major proto-facing administrative gap outside app authoring.

## Progress

- [x] (2026-03-07 12:09Z) Collected the auth, domain, workspace, and tunnel gap set from `api.proto`.
- [ ] Add token-flow and auth-token helpers as public Rust services or helper types.
- [ ] Add domain management support.
- [ ] Add workspace utility support.
- [ ] Decide whether `TunnelStart` and `TunnelStop` should be part of `sandbox.rs` or a new tunnel-specific module.
- [ ] Add tests, exports, and docs updates.

## Surprises & Discoveries

- Observation: `modal-go` includes an auth token manager abstraction even though the Rust crate currently stops at static config loading.
  Evidence: `modal-labs/modal-client` `go/auth_token_manager.go`.
- Observation: The proto surface includes user-facing token flow, token info, domain, workspace, and tunnel RPCs that are not wrapped anywhere in the Rust crate.
  Evidence: `crates/modal-rs/src/api.proto`.
- Observation: Rust already has ad hoc tunnel behavior inside `sandbox.rs` for SSH and published ports, but no direct wrapper for the explicit tunnel service.
  Evidence: `crates/modal-rs/src/sandbox.rs` and `api.proto` `TunnelStart` / `TunnelStop`.

## Decision Log

- Decision: Group these utilities into one plan because they are all account-level or workspace-level administrative surfaces rather than workload objects.
  Rationale: They share little with queue, sandbox, or storage object models and would otherwise leave several tiny plans.
  Date/Author: 2026-03-07 / Codex
- Decision: Defer any browser- or CLI-specific auth UX; expose typed Rust API only.
  Rationale: The goal is crate parity, not a separate interactive auth tool.
  Date/Author: 2026-03-07 / Codex

## Outcomes & Retrospective

Initial state: the crate connects with static credentials and environment overrides, but it cannot drive token flows, domain management, or workspace reports. Completion means these administrative capabilities are available to Rust callers through typed APIs and documented location choices.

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

## Validation and Acceptance

Acceptance is met when a Rust user can:

- Start and wait on token flows or inspect token info through typed methods.
- List or create domains and verify certificate status where supported.
- Query workspace name or billing data.
- Start or stop explicit tunnels if the final design exposes them.

Tests must cover streaming or polling behavior where applicable and preserve the crate’s green standard quality gates.

## Idempotence and Recovery

This work is additive and can be landed domain by domain inside the plan. If tunnel start/stop clearly belongs in `sandbox.rs`, move only that piece there and keep the rest of the plan intact. If any RPC proves effectively internal or unstable, record the exclusion in `Decision Log` and leave it out of the public API instead of inventing an unsupported abstraction.

## Artifacts and Notes

    Proto families in scope:
    - auth/token: AuthTokenGet, TokenFlowCreate, TokenFlowWait, TokenInfoGet
    - domains: DomainCreate, DomainList, DomainCertificateVerify
    - workspace: WorkspaceNameLookup, WorkspaceBillingReport
    - tunnels: TunnelStart, TunnelStop

## Interfaces and Dependencies

Expected files and surfaces:

- `crates/modal-rs/src/client.rs`
- New modules for token flow, domains, and workspace utilities
- Possibly `crates/modal-rs/src/sandbox.rs` if tunnel start/stop is placed there
- `crates/modal-rs/src/lib.rs`
- `docs/product-specs/modal-rs-surface.md`

The final public API should keep auth and workspace concerns separate from workload object types while still being reachable from `ModalClient`.
