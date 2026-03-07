You are working in `/Users/mish/sandboxes/modal-rs`. Follow every applicable `AGENTS.md` instruction in the repo.

Pick up this specific execution plan and complete it in this run:

- Plan file: `docs/exec-plans/todo/sdk-parity-tracker.md`
- Plan title: `Modal Rust SDK Parity Tracker`
- Goal: bring the umbrella parity tracker to a truthful completed state once the remaining child plans are resolved, with the tracker and surface docs matching the real repository state.

Objectives:

1. Move this exact plan from `docs/exec-plans/todo` to `docs/exec-plans/active` immediately when you pick it up.
2. Read the full tracker and the current execution-plan directories before editing:
   - `docs/exec-plans/todo/`
   - `docs/exec-plans/active/`
   - `docs/exec-plans/completed/`
   - `docs/product-specs/modal-rs-surface.md`
   - `crates/modal-rs/src/lib.rs`
3. Treat this as a coordination-and-truth-maintenance task, not a feature build. The tracker should only be completed when the remaining child plans are either completed or intentionally closed with documented rationale.
4. Keep the ExecPlan as a living document: update `Progress`, `Surprises & Discoveries`, `Decision Log`, `Outcomes & Retrospective`, and artifacts as work proceeds.
5. Keep changes scoped to this plan. Do not revert or absorb unrelated dirty files already present in the worktree.
6. Run any quality gates that are actually required by the tracker’s final state; if no code changes are needed beyond docs, verify the relevant repo state directly and say so explicitly.
7. Update `docs/product-specs/modal-rs-surface.md` or other docs only if the tracker uncovers a concrete mismatch with the actual public exports.
8. When the tracker is fully updated and verified, move it from `docs/exec-plans/active` to `docs/exec-plans/completed` before you finish.
9. Do not commit or push unless explicitly asked.

Important constraints:

- Diagnose from direct evidence before changing tracker status.
- Do not mark unfinished child plans complete.
- If a child plan is intentionally out of scope or superseded, document that in the tracker and the relevant plan instead of silently removing it.
- Keep the tracker aligned with the actual plan directories and real export surface in `lib.rs`.

Success criteria:

- `sdk-parity-tracker.md` no longer exists in `docs/exec-plans/todo` or `docs/exec-plans/active`.
- `sdk-parity-tracker.md` exists in `docs/exec-plans/completed` with statuses that match the real child-plan state.
- The tracker’s acceptance criteria are satisfied or any remaining exclusions are explicitly documented.

Final response format:

- Current state
- Deviations vs docs
- Migration candidates/steps
- Verification checklist

Use clickable file references in the response.
