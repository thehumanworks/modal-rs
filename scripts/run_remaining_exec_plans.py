#!/usr/bin/env python3
from __future__ import annotations

import pathlib
import subprocess
import sys


REPO_ROOT = pathlib.Path(__file__).resolve().parents[1]
TODO_DIR = REPO_ROOT / "docs/exec-plans/todo"
ACTIVE_DIR = REPO_ROOT / "docs/exec-plans/active"
COMPLETED_DIR = REPO_ROOT / "docs/exec-plans/completed"


def list_todo_plans() -> list[pathlib.Path]:
    return sorted(path for path in TODO_DIR.glob("*.md") if path.is_file())


def extract_title(text: str) -> str:
    for line in text.splitlines():
        stripped = line.strip()
        if stripped.startswith("# "):
            return stripped[2:].strip()
    raise ValueError("missing top-level title")


def extract_purpose_summary(text: str) -> str:
    marker = "## Purpose / Big Picture"
    if marker not in text:
        raise ValueError("missing Purpose / Big Picture section")

    section = text.split(marker, 1)[1]
    lines = []
    started = False
    for raw_line in section.splitlines():
        line = raw_line.strip()
        if not started:
            if not line:
                continue
            started = True
        if started and not line:
            break
        lines.append(line)

    if not lines:
        raise ValueError("empty Purpose / Big Picture section")

    return " ".join(lines)


def build_prompt(plan_path: pathlib.Path) -> str:
    text = plan_path.read_text(encoding="utf-8")
    title = extract_title(text)
    purpose = extract_purpose_summary(text)
    relative_path = plan_path.relative_to(REPO_ROOT).as_posix()
    basename = plan_path.name

    return f"""You are working in {REPO_ROOT}. Follow every applicable AGENTS.md instruction in the repo.

Pick up this specific execution plan and complete it in this run:
- Plan file: {relative_path}
- Plan title: {title}
- Purpose summary: {purpose}

Requirements:
1. Move this exact plan from docs/exec-plans/todo to docs/exec-plans/active immediately when you pick it up.
2. Read the full plan and all plausibly affected files before editing.
3. Research as needed from the local repo first; use external docs only when the local repo and proto surface leave a real gap.
4. Implement the plan end to end. Keep the ExecPlan living document accurate as work proceeds.
5. Keep changes scoped to this specific plan. Do not revert or absorb unrelated dirty files.
6. Run the required quality gates after implementation:
   - cargo fmt --all
   - cargo clippy -p modal-rs -- -D warnings
   - cargo test -p modal-rs
   - cargo build -p modal-rs --release
7. Update docs/product-specs/modal-rs-surface.md and AGENTS.md if the public API or durable repo knowledge changes.
8. When the plan is fully implemented and verified, move it from docs/exec-plans/active to docs/exec-plans/completed before you finish.
9. Do not commit or push unless explicitly asked.

Important constraints:
- Diagnose from direct evidence before fixing anything.
- Implement only the minimal surface needed for the confirmed scope.
- Prefer typed Rust-facing APIs over exposing raw generated protobuf request/response types.
- Preserve existing service-namespace patterns unless the code or proto evidence forces a different choice.
- If any quality gate is blocked by environment constraints, state the exact blocker, what you verified instead, and the exact command a user should run.

Success condition for this run:
- {basename} no longer exists in docs/exec-plans/todo or docs/exec-plans/active.
- {basename} exists in docs/exec-plans/completed with updated Progress/Outcomes showing completion.
- The relevant code/docs changes are implemented and verified.

Final response format:
- Current state
- Deviations vs docs
- Migration candidates/steps
- Verification checklist

Use clickable file references in the response."""


def verify_plan_completed(basename: str) -> None:
    todo_path = TODO_DIR / basename
    active_path = ACTIVE_DIR / basename
    completed_path = COMPLETED_DIR / basename

    if todo_path.exists():
        raise RuntimeError(f"{basename} is still in todo: {todo_path}")
    if active_path.exists():
        raise RuntimeError(f"{basename} is still in active: {active_path}")
    if not completed_path.exists():
        raise RuntimeError(f"{basename} was not moved to completed: {completed_path}")


def run_one(plan_path: pathlib.Path) -> None:
    prompt = build_prompt(plan_path)
    print(f"=== Running plan: {plan_path.name} ===", flush=True)
    result = subprocess.run(
        ["codex", "exec", "--yolo", prompt],
        cwd=REPO_ROOT,
        check=False,
    )
    if result.returncode != 0:
        raise RuntimeError(
            f"codex exec failed for {plan_path.name} with exit code {result.returncode}"
        )
    verify_plan_completed(plan_path.name)
    print(f"=== Completed plan: {plan_path.name} ===", flush=True)


def main() -> int:
    plans = list_todo_plans()
    if not plans:
        print("No todo exec plans remain.", flush=True)
        return 0

    while True:
        plans = list_todo_plans()
        if not plans:
            print("All todo exec plans are completed.", flush=True)
            return 0
        run_one(plans[0])


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except KeyboardInterrupt:
        print("Interrupted.", file=sys.stderr)
        raise SystemExit(130)
