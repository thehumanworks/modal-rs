# modalrs CLI Remaining Command Surface Parity

This ExecPlan is a living document. The sections `Progress`, `Surprises & Discoveries`, `Decision Log`, and `Outcomes & Retrospective` must be kept up to date as work proceeds.

`PLANS.md` was not found at the repository root at the time of writing. This document must be maintained in accordance with `/Users/mish/.codex/skills/exec-plan/EXECPLAN.md` unless a repo-level `PLANS.md` is later added.

## Purpose / Big Picture

After this plan lands, `modalrs` should close the remaining non-authoring command-surface gaps versus Python `modal` that are proto-feasible and operationally useful: missing `app` subcommands, `dict`, `container`, optional hidden `cluster`, and parity-level observability/config affordances where protocol support exists.

This plan intentionally excludes storage and shell/image parity already covered by dedicated existing plans.

## Progress

- [x] (2026-03-09 13:25Z) Compared Python and Rust command trees using live `modal --help` and `cargo run -p modalrs-cli -- --help`.
- [x] (2026-03-09 13:25Z) Verified Rust SDK already supports dict APIs and app rollback APIs, but CLI does not expose full parity.
- [x] (2026-03-09 13:25Z) Verified container/cluster command parity requires new SDK wrappers.
- [ ] Extend `modalrs app` with `rollback` and `dashboard`.
- [ ] Add `modalrs dict` command family.
- [ ] Add `modalrs container` command family after SDK container wrapper plan lands.
- [ ] Add optional hidden `modalrs cluster` command family after SDK cluster wrapper plan lands.
- [ ] Evaluate and implement proto-supported observability parity additions (`billing report`) where practical.
- [ ] Document and explicitly defer non-proto or low-value commands (`changelog` HTTP fetch semantics).
- [ ] Add tests and live integration validation with cleanup.

## Surprises & Discoveries

- Observation: `modalrs app` currently exposes `list/logs/history/stop` but not Python `rollback` or `dashboard`.
  Evidence: `cargo run -p modalrs-cli -- app --help` vs `modal app --help`.
- Observation: `modalrs` has no `dict` command even though `modal-rs` SDK exports `DictService` with create/list/get/update/clear/delete capabilities.
  Evidence: `crates/modal-rs/src/lib.rs` and `crates/modal-rs/src/dict.rs`.
- Observation: Python `queue` CLI lacks put/get while `modalrs queue` already includes them, so queue parity is already sufficient and not a blocker.
  Evidence: `modal queue --help` and `cargo run -p modalrs-cli -- queue --help`.
- Observation: Python `changelog` command is an HTTP markdown fetch/parsing utility and not a protobuf-backed service behavior.
  Evidence: `modal-labs/modal-client` `py/modal/cli/changelog.py`.
- Observation: Python cluster command is hidden and read-oriented, consistent with limited protocol support.
  Evidence: `py/modal/cli/entry_point.py` and `py/modal/cli/cluster.py`.

## Decision Log

- Decision: Prioritize command families that exercise existing or newly wrapped SDK services (`dict`, `container`, `app rollback/dashboard`) before optional utilities.
  Rationale: Maximizes parity impact per implementation effort.
  Date/Author: 2026-03-09 / Codex
- Decision: Treat `changelog` as explicitly deferred for proto-bounded parity.
  Rationale: It is not a control-plane RPC behavior and can be added later as a utility command.
  Date/Author: 2026-03-09 / Codex
- Decision: Keep `cluster` command hidden/experimental if implemented, matching Python’s product posture.
  Rationale: Upstream command is hidden and protocol coverage is limited.
  Date/Author: 2026-03-09 / Codex
- Decision: Reuse existing `ops` architecture and avoid direct protobuf calls in `cli.rs`.
  Rationale: Aligns with repository conventions and improves testability.
  Date/Author: 2026-03-09 / Codex

## Outcomes & Retrospective

Initial state: `modalrs` covers many operator workflows but still misses key command families present in Python CLI.

Target state: missing high-value command families are present with typed ops backends and tested behavior; deferred commands are explicitly documented with rationale.

Final retrospective should include an updated command matrix and a list of intentionally deferred non-proto utilities.

## Context and Orientation

Local files:

    crates/modalrs-cli/src/cli.rs
    crates/modalrs-cli/src/ops/mod.rs
    crates/modal-rs/src/dict.rs
    crates/modal-rs/src/app.rs
    crates/modal-rs/src/lib.rs

Related plans:

    docs/exec-plans/completed/modalrs-sdk-container-and-cluster-surface.md
    docs/exec-plans/todo/modalrs-storage-and-sandbox-file-management.md  (covers `nfs` + volume lifecycle)

Python references:

    modal-labs/modal-client
    - py/modal/cli/app.py
    - py/modal/cli/dict.py
    - py/modal/cli/container.py
    - py/modal/cli/cluster.py
    - py/modal/cli/billing.py
    - py/modal/cli/changelog.py

## Plan of Work

Begin with low-risk additions that require no new SDK wrappers:

1) Extend `app` CLI with rollback and dashboard open-by-ID/name behavior.
2) Add `dict` command family with create/list/clear/delete/get/items and JSON support aligned with current CLI patterns.

Next, after SDK container/cluster wrappers are merged, add `container` commands (`list`, `logs`, `exec`, `stop`) and optional hidden `cluster` commands (`list`, `shell`/`exec` variant based on SDK surface).

Then add proto-supported observability parity where practical, starting with `billing report` because `WorkspaceBillingReport` already exists in SDK. Keep output formatting consistent with current table/JSON styles.

Document explicit deferrals (`changelog`) and keep compatibility notes in docs/product specs.

## Concrete Steps

Run all commands from `/Users/mish/sandboxes/modal-rs`.

Baseline comparison:

    modal app --help
    modal dict --help
    modal container --help
    modal queue --help
    modal billing --help
    cargo run -p modalrs-cli -- app --help
    cargo run -p modalrs-cli -- queue --help
    cargo run -p modalrs-cli -- --help

Local code inspection:

    rg -n "enum Command|enum AppSubcommand|enum QueueSubcommand" crates/modalrs-cli/src/cli.rs
    rg -n "app_history|app_stop|list_apps|dict|container|billing" crates/modalrs-cli/src/ops/mod.rs
    sed -n '1,320p' crates/modal-rs/src/dict.rs
    sed -n '700,920p' crates/modal-rs/src/app.rs

Suggested integration tests:

    cargo test -p modalrs-cli app_rollback_live_roundtrip -- --ignored --exact
    cargo test -p modalrs-cli dict_roundtrip_live -- --ignored --exact
    cargo test -p modalrs-cli container_exec_live_roundtrip -- --ignored --exact
    cargo test -p modalrs-cli billing_report_live_roundtrip -- --ignored --exact

Verification gates:

    cargo fmt --all
    cargo clippy -p modal-rs -- -D warnings
    cargo test -p modal-rs
    cargo build -p modal-rs --release
    cargo clippy -p modalrs-cli -- -D warnings
    cargo test -p modalrs-cli
    cargo build -p modalrs-cli --release

## Validation and Acceptance

Acceptance is met when:

- `modalrs app` includes rollback and dashboard capabilities,
- `modalrs dict` exists and covers key management/inspection flows,
- `modalrs container` exists with list/exec/stop behavior using typed SDK wrappers,
- optional hidden `cluster` parity is either implemented or explicitly deferred with protocol justification,
- proto-backed observability additions (at least billing report) are implemented or explicitly scoped out with evidence,
- tests and live validation demonstrate behavior and cleanup.

Final report must include validation mode, commands executed, observed results, resource IDs created, and cleanup status.

## Idempotence and Recovery

Keep command additions additive and backward compatible with existing global flags/output modes.

For destructive commands (dict clear/delete, app rollback), preserve explicit confirmation/force semantics aligned with current CLI conventions.

Integration tests must use throwaway resource names and guarantee cleanup. On cleanup failure, record IDs and attempted operations before reruns.

If SDK container wrappers are delayed, land independent app/dict/billing work first and mark container/cluster steps as blocked by dependency in `Progress`.

## Artifacts and Notes

Gap snapshot at plan creation:

    Present in Python CLI but missing in modalrs CLI:
    - app rollback
    - app dashboard
    - dict command family
    - container command family
    - billing command family
    - hidden cluster command family (optional parity)

Already covered elsewhere:

    - nfs and advanced volume lifecycle: `modalrs-storage-and-sandbox-file-management.md`
    - top-level shell + launch resources: `modalrs-shell-flow.md` and run/deploy/serve/launch plan

Deferred candidate with proof:

    - `changelog` is HTTP-based markdown parsing utility (`py/modal/cli/changelog.py`), not protobuf-backed control-plane behavior.

## Interfaces and Dependencies

Expected files:

- `crates/modalrs-cli/src/cli.rs`
- `crates/modalrs-cli/src/ops/mod.rs` and split ops modules as needed
- test files in `crates/modalrs-cli/tests/`
- docs updates (`docs/product-specs/modal-rs-surface.md`, possibly `docs/architecture/ARCHITECTURE.md`)

Dependencies:

- Hard dependency for `container`/`cluster` commands: `docs/exec-plans/completed/modalrs-sdk-container-and-cluster-surface.md`
- No dependency for app/dict/billing command additions.

Explicit non-goals:

- Reimplementing `changelog` in this plan unless scope is revised.
- Duplicating NFS/volume work already in dedicated storage plan.

Change note (2026-03-09 / Codex): Created this ExecPlan to close remaining proto-feasible CLI command-surface gaps after accounting for existing image/storage/shell and new SDK container/cluster parity tracks.
