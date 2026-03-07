You are working in `/Users/mish/sandboxes/modal-rs`. Follow every applicable `AGENTS.md` instruction in the repo.

Pick up this specific execution plan and complete it in this run:

- Plan file: `docs/exec-plans/todo/sandbox-snapshots-and-connectivity.md`
- Plan title: `Sandbox Snapshots And Connectivity Parity`
- Goal: add the missing advanced sandbox lifecycle features to the Rust SDK, including connect tokens, tags, resource usage, snapshots/restore, and any required task-router-backed directory helpers.

Objectives:

1. Move this exact plan from `docs/exec-plans/todo` to `docs/exec-plans/active` immediately when you pick it up.
2. Read the full plan and all plausibly affected files before editing. Start with:
   - `crates/modal-rs/src/api.proto`
   - `crates/modal-rs/src/task_command_router.proto`
   - `crates/modal-rs/src/sandbox.rs`
   - `crates/modal-rs/src/sandbox_filesystem.rs`
   - `crates/modal-rs/src/client.rs`
   - `crates/modal-rs/src/lib.rs`
   - `docs/product-specs/modal-rs-surface.md`
3. Extend the existing sandbox surface additively; only introduce a new snapshot-specific type/module if the proto and public API shape clearly justify it.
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
- Keep the public surface typed; do not leak raw protobuf messages when a narrow result struct is more appropriate.
- Preserve current sandbox exec/filesystem behavior; do not regress existing features while adding snapshots/connectivity.
- If task-router directory helpers prove partially unsupported, isolate that limitation and document it instead of weakening the rest of the sandbox work.
- If any quality gate is blocked by environment constraints, state the exact blocker, what you verified instead, and the exact command a user should run.

Success criteria:

- `sandbox-snapshots-and-connectivity.md` no longer exists in `docs/exec-plans/todo` or `docs/exec-plans/active`.
- `sandbox-snapshots-and-connectivity.md` exists in `docs/exec-plans/completed` with updated `Progress`/`Decision Log`/`Outcomes`.
- The missing snapshot/connectivity/tag/resource-usage surface described by the plan is implemented and verified, or any intentional exclusions are explicitly documented.

Final response format:

- Current state
- Deviations vs docs
- Migration candidates/steps
- Verification checklist

Use clickable file references in the response.
