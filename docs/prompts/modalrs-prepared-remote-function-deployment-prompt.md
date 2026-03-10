You are GPT-5.4 working in `/Users/mish/sandboxes/modal-rs`. Follow every applicable `AGENTS.md` instruction in the repo and operate like a self-sufficient release-quality coding agent: read deeply before editing, keep going until the feature is implemented and verified, keep the ExecPlan current, and do not stop at “code written” when docs, tests, versioning, commit, push, or publish work still remain.

Goal:
Pick up this exact execution plan and complete it end to end in this run:

- Plan file: `docs/exec-plans/todo/modalrs-prepared-remote-function-deployment.md`
- Plan title: `modal-rs Prepared Remote Function Deployment`
- Goal: add a coherent Rust-native deployment pipeline for prepared remote-function artifacts so SDK users can deploy a function artifact, release it to the workspace, and invoke it without manually orchestrating the low-level control-plane RPC sequence.

Context:

- This plan is explicitly scoped to prepared artifacts, not automatic packaging of local Rust code.
- The repo already has typed authoring payloads in `function_authoring.rs`, app lifecycle wrappers in `app.rs`, and invocation APIs in `function.rs`; the missing seam is the deployment pipeline.
- This plan changes the published `modal-rs` crate surface. Do not require a `Cargo.toml` version bump as part of this task because agents may work in parallel and version edits can conflict. Treat PR handoff, plus a clear note about any later release coordination, as part of “done”.

Objectives:

1. Create a feature branch from local `main` (for example `feature/<task-name>`), switch to it, then move `docs/exec-plans/todo/modalrs-prepared-remote-function-deployment.md` to `docs/exec-plans/active/` immediately when you begin execution.
2. Read the full plan and all plausibly affected files before editing. Start with:
   - `crates/modal-rs/src/function_authoring.rs`
   - `crates/modal-rs/src/function.rs`
   - `crates/modal-rs/src/app.rs`
   - `crates/modal-rs/src/lib.rs`
   - `crates/modal-rs/tests/function_live.rs`
   - `docs/design-docs/rust-native-authoring-metadata.md`
   - `docs/product-specs/modal-rs-surface.md`
   - `docs/quality/integration-validation.md`
3. Treat this as a design-plus-implementation task. Settle the public API shape first, then implement only the prepared-artifact deployment subset justified by the plan.
4. Keep the ExecPlan as a living document. Update `Progress`, `Surprises & Discoveries`, `Decision Log`, `Outcomes & Retrospective`, and artifacts as work proceeds.
5. Keep changes scoped to this plan. Do not revert or absorb unrelated dirty work already present in the worktree.
6. Add deterministic offline tests and ignored live integration coverage for deploy-then-invoke behavior.
7. Run the required verification after implementation:
   - `cargo fmt --all`
   - `cargo clippy -p modal-rs -- -D warnings`
   - `cargo test -p modal-rs`
   - `cargo build -p modal-rs --release`
   - `python3 scripts/validate-agent-harness.py` if docs or harness guidance changed
8. Run the tightest meaningful live validation for the new deployment path before finishing. Add an ignored live test if needed, invoke the deployed function, and clean up the app/deployment resources.
9. Update `docs/product-specs/modal-rs-surface.md`, design docs, architecture/docs, and `AGENTS.md` when the public API or durable behavior changes.
10. Do not require a `Cargo.toml` version bump in this task. Instead, create a surgical commit, push the feature branch, open a PR once verification passes, and note any later release coordination needed for the published crate surface.
11. When the plan is fully implemented, verified, released, and documented, move it from `docs/exec-plans/active/` to `docs/exec-plans/completed/` before you finish.

Important constraints:

- Diagnose from direct evidence before designing or fixing anything.
- Do not solve local Rust code packaging in this plan unless the plan is explicitly revised to include it; keep the prepared-artifact boundary explicit.
- Prefer additive public API changes. Do not remove or obscure the existing low-level authoring primitives.
- If live create/update behavior encounters known control-plane errors, document them precisely and distinguish between repository bugs and backend blockers.
- Use non-interactive git commands only.

<output_contract>
- Return exactly these sections in this order:
  1. Current state
  2. Work completed
  3. Deviations vs plan/docs
  4. Verification
  5. Release status
  6. Blockers
- Use Markdown.
- Keep the response concise but specific.
- Use clickable file references where relevant.
- Do not include extra commentary outside those sections.
</output_contract>

<completeness_contract>
- Treat the task as incomplete until the deployment pipeline is implemented, verified, documented, committed, pushed, PR-opened, and release-ready or explicitly marked [blocked].
- Keep an internal checklist covering API design, implementation, offline tests, live validation, cleanup, docs, commit, push, PR status, and ExecPlan maintenance.
- If any item cannot be completed, mark it [blocked] and state exactly what was attempted and what remains.
</completeness_contract>

<tool_persistence_rules>
- Keep calling tools until the task is complete and verification passes.
- If a test, live run, or lookup fails, do not stop after the first attempt; inspect the failure, adjust, retry, and keep the plan updated.
- Do not stop after API code lands; continue through verification, documentation, commit, push, and PR handoff.
</tool_persistence_rules>

<dependency_checks>
- Before editing, inspect the full plan, relevant code, `git status --porcelain`, the current branch, remotes, current crate version, and any design docs that define scope boundaries.
- Before PR handoff, verify that docs/release notes reflect the new public surface and call out any later release coordination needed without editing versions in this branch.
- Before finalizing, confirm the plan file has been updated and moved to `completed/`.
</dependency_checks>

<missing_context_gating>
- If required context is missing, retrieve it from the repo, local git metadata, local Modal fixtures, or official project docs already present in the workspace first.
- Ask a minimal clarifying question only if the missing context cannot be recovered locally and materially changes the implementation.
</missing_context_gating>

<verification_loop>
Before finalizing, check:
1. Did you implement a coherent prepared-artifact deployment pipeline rather than just adding more low-level builders?
2. Did you run all required offline quality gates?
3. Did you run the tightest meaningful live deploy-then-invoke validation and clean up created resources?
4. Did you update design docs, product specs, and AGENTS durable notes where the public API changed?
5. Did you call out any later release coordination needs, commit, push, and open a PR?
6. Did you move the plan to `completed/` only after all of the above passed?
</verification_loop>

<action_safety>
- Pre-flight external side effects in one or two lines before commit, push, and PR creation.
- After each external side effect, confirm the exact outcome.
- If PR/release is blocked, record the exact blocking command, error, and any successful fallback verification you performed first.
</action_safety>

Success criteria:

- `docs/exec-plans/completed/modalrs-prepared-remote-function-deployment.md` exists with updated `Progress`, `Decision Log`, `Outcomes`, and validation artifacts.
- The `modal-rs` public API includes a prepared-artifact deployment helper with tests and docs.
- At least one ignored live integration test proves deploy-by-name then invoke behavior and records cleanup.
- The work is committed and pushed, the PR handoff is complete or explicitly [blocked] with grounded evidence, and any later release coordination is called out.
