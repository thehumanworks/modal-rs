# Codex Loop Spec (Headless Automation)

## Goal

Provide a deterministic loop that:
1) picks the next task,
2) runs a Codex headless agent to complete it,
3) runs a second headless agent to review results,
4) re-runs the worker if review requests improvements,
5) advances to the next task.

## Codex Headless Mode Reference

The Rust Codex CLI exposes non-interactive mode via `codex exec` (also `codex-exec`). The loop relies on these behaviors:

- `codex exec PROMPT` runs until completion and exits.
- The prompt can be passed via stdin.
- `--output-schema FILE` enforces JSON output shape for the final response.
- `-o/--output-last-message FILE` writes the final response to disk.
- `--json` outputs JSONL events (optional for debugging).
- `--sandbox` and `--full-auto` select sandbox policy.

## Loop Mechanics

### Task Source

- Tasks are read from `specs/task-queue.md`.
- Format: `- [ ] TASK_ID: description`.
- The loop marks tasks as:
  - `[~]` in progress
  - `[x]` done

### Worker Pass

- Runs `codex exec` with:
  - `--sandbox workspace-write`
  - `--full-auto`
  - `--output-schema` (worker schema)
  - `--output-last-message` (JSON file)

- Worker prompt instructs:
  - implement the task,
  - run relevant tests (or explain why skipped),
  - output JSON matching the schema.

### Review Pass

- Runs a second `codex exec` to review:
  - checks `git status` and `git diff`,
  - verifies task scope and tests,
  - outputs JSON verdict: `accept` or `improve`.

### Improvement Loop

- If review verdict is `improve`, the script re-runs the worker with review feedback appended.
- Loop ends after `MAX_REVISIONS` attempts or `accept`.

## Output Artifacts

- `./.codex/codex-loop/` stores:
  - worker/reviewer schemas
  - per-task run logs and JSON outputs

## Safety

- The loop does not commit or push changes.
- Any non-zero exit halts the loop and leaves the task marked `[ ]`.

## Script

See `codex-loop.sh` in repo root.
