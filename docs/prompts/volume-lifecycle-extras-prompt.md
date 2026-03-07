You are working in `/Users/mish/sandboxes/modal-rs`. Follow every applicable `AGENTS.md` instruction in the repo.

Pick up this specific execution plan and complete it in this run:

- Plan file: `docs/exec-plans/todo/volume-lifecycle-extras.md`
- Plan title: `Volume Lifecycle Extras Parity`
- Goal: finish the remaining volume administrative surface in `VolumeService` by adding commit, reload, and rename support with tests and docs aligned to the existing volume model.

Objectives:

1. Move this exact plan from `docs/exec-plans/todo` to `docs/exec-plans/active` immediately when you pick it up.
2. Read the full plan and all plausibly affected files before editing. Start with:
   - `crates/modal-rs/src/api.proto`
   - `crates/modal-rs/src/volume.rs`
   - `crates/modal-rs/src/lib.rs`
   - `docs/product-specs/modal-rs-surface.md`
3. Keep the work inside the existing volume surface unless direct evidence forces a tiny helper extraction.
4. Keep the ExecPlan as a living document: update `Progress`, `Surprises & Discoveries`, `Decision Log`, `Outcomes & Retrospective`, and artifacts as work proceeds.
5. Keep changes scoped to this plan. Do not revert or absorb unrelated dirty files already present in the worktree.
6. Run the required quality gates after implementation:
   - `cargo fmt --all`
   - `cargo clippy -p modal-rs -- -D warnings`
   - `cargo test -p modal-rs`
   - `cargo build -p modal-rs --release`
7. Update `docs/product-specs/modal-rs-surface.md`, architecture/docs, and `AGENTS.md` if the public API or durable repo knowledge changes.
8. When the plan is fully implemented and verified, move it from `docs/exec-plans/active` to `docs/exec-plans/completed` before you finish.
9. Do not commit or push unless explicitly asked.

Important constraints:

- Diagnose from direct evidence before fixing anything.
- Keep the public API an additive extension of `VolumeService`; do not create a new top-level namespace unless the code or proto evidence forces it.
- Prefer narrow result/option structs only if the RPCs actually justify them; otherwise add methods directly.
- If any quality gate is blocked by environment constraints, state the exact blocker, what you verified instead, and the exact command a user should run.

Success criteria:

- `volume-lifecycle-extras.md` no longer exists in `docs/exec-plans/todo` or `docs/exec-plans/active`.
- `volume-lifecycle-extras.md` exists in `docs/exec-plans/completed` with updated `Progress`/`Decision Log`/`Outcomes`.
- `VolumeService` exposes commit, reload, and rename with tests and verified quality gates.

Final response format:

- Current state
- Deviations vs docs
- Migration candidates/steps
- Verification checklist

Use clickable file references in the response.
