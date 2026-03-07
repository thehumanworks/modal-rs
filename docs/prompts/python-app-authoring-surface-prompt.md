You are working in `/Users/mish/sandboxes/modal-rs`. Follow every applicable `AGENTS.md` instruction in the repo.

Pick up this specific execution plan and complete it in this run:

- Plan file: `docs/exec-plans/todo/python-app-authoring-surface.md`
- Plan title: `Python App Authoring Surface Benchmark`
- Goal: design and implement a coherent Rust-native answer for the Python-only app-authoring gap, starting with at least one stable, test-covered subset that maps cleanly from the proto surface.

Objectives:

1. Move this exact plan from `docs/exec-plans/todo` to `docs/exec-plans/active` immediately when you pick it up.
2. Read the full plan and all plausibly affected files before editing. Start with:
   - `crates/modal-rs/src/api.proto`
   - `crates/modal-rs/src/app.rs`
   - `crates/modal-rs/src/function.rs`
   - `crates/modal-rs/src/lib.rs`
   - `docs/product-specs/modal-rs-surface.md`
   - any new or existing design doc under `docs/` that should hold the Rust-native authoring decision
3. Treat this as a design-and-implementation task, not a blind parity sprint. Establish the Rust-native shape first, then implement only the first defensible subset.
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

- Diagnose from direct evidence before fixing or designing anything.
- Do not copy Python decorator semantics blindly. Use Python only as a benchmark reference.
- Prefer a Rust-native API shape and implement only the minimal stable subset justified by the proto surface and the chosen design.
- If some Python-benchmark features clearly belong outside `modal-rs`, document that explicitly in the plan and the design doc instead of leaving it ambiguous.
- If any quality gate is blocked by environment constraints, state the exact blocker, what you verified instead, and the exact command a user should run.

Success criteria:

- `python-app-authoring-surface.md` no longer exists in `docs/exec-plans/todo` or `docs/exec-plans/active`.
- `python-app-authoring-surface.md` exists in `docs/exec-plans/completed` with updated `Progress`/`Decision Log`/`Outcomes`.
- A design doc exists or is updated under `docs/` describing the chosen Rust-native authoring model.
- At least one implemented, test-covered subset is landed in `crates/modal-rs` and verified.

Final response format:

- Current state
- Deviations vs docs
- Migration candidates/steps
- Verification checklist

Use clickable file references in the response.
