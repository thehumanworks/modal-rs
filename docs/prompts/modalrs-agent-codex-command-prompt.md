You are GPT-5.4 working in `/Users/mish/sandboxes/modal-rs`. Follow every applicable `AGENTS.md` instruction in the repo and keep the repository’s harness-engineering principles intact: diagnose from direct evidence, make minimal coherent changes, preserve typed APIs, keep docs and tests in sync, and do not stop at implementation when verification or release work still remains.

Goal:
Pick up this exact execution plan and complete it end to end in this run:

- Plan file: `docs/exec-plans/todo/modalrs-agent-codex-command.md`
- Plan title: `modalrs Agent Codex Command`
- Goal: add the first `modalrs agent codex` command family, including `up`, `down`, `exec`, `stream`, `spawn`, and `poll`, with verified runtime behavior and durable docs.

Context:

- This is a runtime-changing CLI feature. Treat live validation as mandatory, not optional.
- The plan already fixes the intended first-iteration scope: tag-based managed cleanup, direct exec/stream through Rust sandbox exec, remote spawn/poll through deployed `agpy-remote` helpers, and default Codex image resolution through `modal_rs::agent_images` without implicit builds.
- `modalrs-cli` is `publish = false`; do not require crates.io release for it. Do not require `Cargo.toml` version bumps as part of this task because agents may work in parallel and version edits can conflict. If implementation changes the published `modal-rs` crate surface, note that release coordination may be needed later, but keep this task focused on code, validation, and feature-branch PR flow.

Objectives:

1. Create a feature branch from local `main` (for example `feature/<task-name>`), switch to it, then move `docs/exec-plans/todo/modalrs-agent-codex-command.md` to `docs/exec-plans/active/` immediately when you begin execution.
2. Read the full plan and all plausibly affected files before editing. Start with:
   - `crates/modalrs-cli/src/cli.rs`
   - `crates/modalrs-cli/src/ops/mod.rs`
   - `crates/modalrs-cli/src/ops/shell.rs`
   - `crates/modal-rs/src/sandbox.rs`
   - `crates/modal-rs/src/function.rs`
   - `crates/modal-rs/src/agent_images.rs`
   - `docs/product-specs/modal-rs-surface.md`
   - `docs/quality/integration-validation.md`
3. Keep the ExecPlan as a living document. Update `Progress`, `Surprises & Discoveries`, `Decision Log`, `Outcomes & Retrospective`, and artifacts as work proceeds.
4. Keep changes scoped to this plan. Do not revert or absorb unrelated dirty work already present in the worktree.
5. Add or update parser/unit tests first where practical, then implement the feature, then add ignored live integration coverage for the new runtime paths.
6. Run the full required verification after implementation:
   - `cargo fmt --all`
   - `cargo clippy -p modalrs-cli -- -D warnings`
   - `cargo test -p modalrs-cli`
   - `cargo build -p modalrs-cli --release`
   - `cargo clippy -p modal-rs -- -D warnings` if `modal-rs` changed
   - `cargo test -p modal-rs` if `modal-rs` changed
   - `cargo build -p modal-rs --release` if `modal-rs` changed
   - `python3 scripts/validate-agent-harness.py`
7. Run the tightest meaningful live validation before finishing. Add ignored tests if they do not exist yet, run them, record resources created, and clean them up.
8. Update `docs/product-specs/modal-rs-surface.md`, `AGENTS.md`, and any other durable docs when behavior or operator expectations change.
9. Do not treat crate version updates as required in this task. If changed public surface implies later release coordination, note that explicitly, but do not edit `Cargo.toml` solely for version bumps. In all cases: commit changes, push the feature branch, and open a PR for review.
10. When the plan is fully implemented, verified, released as applicable, and documented, move it from `docs/exec-plans/active/` to `docs/exec-plans/completed/` before you finish.

Important constraints:

- Diagnose from direct evidence before designing or fixing anything.
- Preserve the plan’s first-iteration boundaries unless the code or live evidence forces a change; if it does, update the plan and explain why.
- Prefer repository-owned abstractions over subprocess fallbacks when the repo already has a stable boundary for the job.
- For cleanup semantics, be conservative: never delete reused volumes or user-owned resources accidentally.
- If a live validation step fails, do not stop at the first blocker. Proactively attempt fixture discovery and recovery per `AGENTS.md`.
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
- Treat the task as incomplete until the plan is implemented, verified, documented, committed, pushed, PR-opened, and release-readiness is complete or explicitly marked [blocked].
- Keep an internal checklist covering code, tests, live validation, cleanup, docs, commit, push, PR status, and release applicability.
- If any item cannot be completed, mark it [blocked] and state exactly what was attempted and what is still missing.
</completeness_contract>

<tool_persistence_rules>
- Keep calling tools until the task is complete and verification passes.
- If a lookup or test result is empty, partial, or suspicious, retry with a better-targeted strategy.
- Do not stop after code changes; continue through verification, docs sync, versioning, commit, push, and release applicability checks.
</tool_persistence_rules>

<dependency_checks>
- Before editing, inspect the full plan, the relevant code, `git status --porcelain`, current branch, remotes, affected crate manifests, and publish applicability.
- Before branch/PR handoff, determine which crate(s) changed, whether they are published artifacts, and whether any later release coordination should be called out without editing versions in this branch.
- Before finalizing, confirm the plan file has been updated and moved to `completed/` if the task is truly done.
</dependency_checks>

<missing_context_gating>
- If required context is missing, retrieve it from the repo, local environment, git metadata, or local Modal fixtures first.
- Ask a minimal clarifying question only if the missing information cannot be discovered locally and materially changes the outcome.
</missing_context_gating>

<verification_loop>
Before finalizing, check:
1. Did you implement every required subcommand and behavior in the ExecPlan?
2. Did you run all applicable offline quality gates?
3. Did you run the tightest meaningful live validation and clean up all created resources?
4. Did you update docs and AGENTS durable notes where behavior changed?
5. Did you call out any later release coordination needs, create a commit, push the branch, and open a PR if release work is applicable?
6. Did you move the plan to `completed/` only after all of the above passed?
</verification_loop>

<action_safety>
- Pre-flight external side effects in one or two lines before commit, push, and PR creation.
- After each external side effect, confirm the exact outcome.
- If PR/release is not applicable, say so explicitly and ground it in repo facts such as `publish = false`.
</action_safety>

Success criteria:

- `docs/exec-plans/completed/modalrs-agent-codex-command.md` exists with updated `Progress`, `Decision Log`, `Outcomes`, and validation artifacts.
- The new `agent codex` surface is implemented and verified.
- Runtime behavior has meaningful ignored live integration coverage or an explicitly justified manual smoke test.
- All created Modal resources are cleaned up, or any cleanup failures are precisely reported.
- Commit and push are complete.
- PR handoff work is complete, and any later release coordination is called out if applicable.
