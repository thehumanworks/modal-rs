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
- [x] (2026-03-09 14:14Z) Added typed SDK container/cluster wrappers (`container.rs`, `cluster.rs`) and exported them through `ModalClient` + `lib.rs`.
- [x] (2026-03-09 14:14Z) Extended `modalrs app` with `rollback` and `dashboard` (with `--no-open` support for automation-safe URL output).
- [x] (2026-03-09 14:14Z) Added `modalrs dict` command family (`create/list/clear/delete/get/items`) with explicit destructive confirmations (`--yes` bypass).
- [x] (2026-03-09 14:14Z) Added `modalrs container` command family (`list/logs/exec/stop`) on typed SDK wrappers, including `sb-`/`ta-` ID support.
- [x] (2026-03-09 14:14Z) Added hidden `modalrs cluster` command family (`list`, `exec`) on typed SDK wrappers.
- [x] (2026-03-09 14:14Z) Added `modalrs billing report` observability command using `WorkspaceBillingReport`.
- [x] (2026-03-09 14:14Z) Documented explicit defer of non-proto utility command parity (`changelog`).
- [x] (2026-03-09 14:14Z) Added parser/unit/live-ignored tests and executed verification + selected live integration tests with cleanup.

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
- Observation: Current Python CLI builds no top-level `billing` command (`modal billing` returns “No such command”), so billing parity in Rust is an additive observability affordance rather than strict command-name parity.
  Evidence: local `modal billing --help` invocation.
- Observation: Python `modal app dashboard` resolves an app identifier and opens `https://modal.com/id/<app-id>`.
  Evidence: local `modal` install (`modal/cli/app.py`) dashboard implementation.
- Observation: `WorkspaceBillingReport` currently rejects empty resolution and old default ranges; requests must specify `resolution` and a recent bounded window.
  Evidence: live integration failure before fix (`Unsupported resolution...`; `Start date ... cannot be before the start of the previous month`), then pass after defaulting to daily resolution + 30-day range.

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
- Decision: Implement typed SDK container/cluster wrappers in this execution loop instead of leaving command work blocked on the separate dependency plan.
  Rationale: The user asked to drive this plan to completion, and the wrappers were the only hard blocker for container/cluster CLI parity.
  Date/Author: 2026-03-09 / Codex
- Decision: Keep cluster parity hidden and command-oriented (`exec`) rather than implementing interactive shell attach in this pass.
  Rationale: Preserves hidden/beta posture while still covering practical parity with available typed APIs.
  Date/Author: 2026-03-09 / Codex
- Decision: Keep `billing report` as a ModalRPC-backed observability addition even though the current Python CLI no longer exposes `modal billing`.
  Rationale: The SDK already exposes `WorkspaceBillingReport`; adding a thin CLI surface provides operational value with low risk.
  Date/Author: 2026-03-09 / Codex

## Outcomes & Retrospective

Initial state: `modalrs` missed `app rollback/dashboard`, full `dict`, `container`, hidden `cluster`, and billing-report observability command coverage.

Final state: `modalrs` now exposes those command families with typed SDK backends, parser/unit coverage, and ignored live tests for the new live command paths. `changelog` remains explicitly deferred as an HTTP utility command outside protobuf-backed parity scope.

Remaining gap from the original checklist: Python’s hidden interactive `cluster shell` UX is still not mirrored exactly; this pass ships hidden `cluster exec` instead.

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

Run all commands from `/Users/mish/.codex/worktrees/6c23/modal-rs`.

Baseline comparison:

    modal app --help
    modal dict --help
    modal container --help
    modal queue --help
    modal billing --help   # expected to report "No such command" in current Python CLI
    cargo run -p modalrs-cli -- app --help
    cargo run -p modalrs-cli -- queue --help
    cargo run -p modalrs-cli -- --help

Local code inspection:

    rg -n "enum Command|enum AppSubcommand|enum QueueSubcommand" crates/modalrs-cli/src/cli.rs
    rg -n "app_history|app_stop|list_apps|dict|container|billing" crates/modalrs-cli/src/ops/mod.rs
    sed -n '1,320p' crates/modal-rs/src/dict.rs
    sed -n '700,920p' crates/modal-rs/src/app.rs

Suggested integration tests:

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

Execution evidence snapshot (2026-03-09):

    - `cargo test -p modal-rs` => 194 passed.
    - `cargo test -p modalrs-cli` => 32 passed; live suites ignored by default.
    - `cargo test -p modalrs-cli dict_roundtrip_live -- --ignored --exact --nocapture` => passed; created/cleaned dict `modalrs-cli-dict-52f863f6dad84873adc97f80bd5e76aa`.
    - `cargo test -p modalrs-cli billing_report_live_roundtrip -- --ignored --exact --nocapture` => passed (after defaulting billing resolution/window).
    - `cargo test -p modalrs-cli container_exec_live_roundtrip -- --ignored --exact --nocapture` => passed; created/cleaned sandbox `sb-izp4sR3Uo1BsbgeP7Hy0lu`.
    - `target/debug/modalrs --help` now includes `dict`, `container`, and `billing`; `modalrs app --help` includes `rollback` and `dashboard`.
    - New live-ignored tests in `crates/modalrs-cli/tests/command_surface_live.rs` cover `dict_roundtrip_live`, `container_exec_live_roundtrip`, and `billing_report_live_roundtrip`.

## Interfaces and Dependencies

Expected files:

- `crates/modalrs-cli/src/cli.rs`
- `crates/modalrs-cli/src/ops/mod.rs` and split ops modules as needed
- test files in `crates/modalrs-cli/tests/`
- `crates/modal-rs/src/container.rs` (new typed SDK wrapper)
- `crates/modal-rs/src/cluster.rs` (new typed SDK wrapper)
- docs updates (`docs/product-specs/modal-rs-surface.md`, possibly `docs/architecture/ARCHITECTURE.md`)

Dependencies:

- The `container`/`cluster` SDK dependency has been implemented in this execution loop, so CLI parity is no longer blocked.
- No remaining hard dependency for app/dict/container/cluster/billing command additions.

Explicit non-goals:

- Reimplementing `changelog` in this plan unless scope is revised.
- Duplicating NFS/volume work already in dedicated storage plan.

Change note (2026-03-09 / Codex): Created this ExecPlan to close remaining proto-feasible CLI command-surface gaps after accounting for existing image/storage/shell and new SDK container/cluster parity tracks.
Change note (2026-03-09 / Codex): Updated after implementation: landed typed SDK container/cluster wrappers, added `modalrs` app/dict/container/hidden-cluster/billing command surfaces, added parser+unit+ignored-live tests, and recorded explicit `changelog` defer rationale.
