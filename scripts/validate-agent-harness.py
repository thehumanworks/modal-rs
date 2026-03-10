#!/usr/bin/env python3
"""Validate the repository's agent-harness integration-validation guidance."""

from __future__ import annotations

from pathlib import Path
import sys


REPO_ROOT = Path(__file__).resolve().parent.parent


def require_contains(path: Path, snippets: list[str]) -> list[str]:
    text = path.read_text(encoding="utf-8")
    missing = [snippet for snippet in snippets if snippet not in text]
    return [f"{path.relative_to(REPO_ROOT)} missing: {snippet}" for snippet in missing]


def main() -> int:
    failures: list[str] = []

    failures.extend(
        require_contains(
            REPO_ROOT / "AGENTS.md",
            [
                "docs/quality/integration-validation.md",
                "agpy i id --codex",
                "## Integration Validation",
                "Treat implementation as incomplete until the tightest meaningful validation has been run.",
                "whether validation was automated or manual,",
                "the cleanup result.",
                "If meaningful integration validation is not possible, say so explicitly and list the missing validation.",
                "python3 scripts/validate-agent-harness.py",
                "make verify",
                "make pre-commit",
                "make integration APP=<existing-app-name>",
                "make install-hooks",
                "the hook runs `make pre-commit` and does not run live integration tests.",
                "if the change adds a new way to integrate with Modal or a new Modal integration point, add an automated ignored integration test for it and run the full integration suite;",
            ],
        )
    )

    failures.extend(
        require_contains(
            REPO_ROOT / "crates/modal-rs/AGENTS.md",
            ["Integration validation runbook: `../../docs/quality/integration-validation.md`"],
        )
    )

    failures.extend(
        require_contains(
            REPO_ROOT / "docs/index.md",
            [
                "quality/integration-validation.md`: live validation and cleanup runbook for agents.",
                "../Makefile`: repo task runner for verification, integration checks, and hook installation.",
            ],
        )
    )

    failures.extend(
        require_contains(
            REPO_ROOT / "docs/quality/integration-validation.md",
            [
                "## When Validation Is Required",
                "## Validation Order",
                "## Sandbox Validation",
                "## Cleanup Requirements",
                "## Final Response Contract",
                "agpy i id --codex",
                "Terminate the sandbox and remove any other temporary resources immediately after validation.",
                "- cleanup result",
                "If integration validation could not be run, the final response must say that explicitly and list the missing validation.",
                "python3 scripts/validate-agent-harness.py",
                "make verify",
                "make pre-commit",
                "make integration APP=<existing-app-name>",
                "## Pre-commit Hooks",
                "make install-hooks",
                "The `.githooks/pre-commit` hook runs:",
                "It does **not** run live integration tests.",
                "If the feature adds a new way to integrate with Modal or a new Modal integration point, add an automated ignored integration test for that path.",
                "When a new `modalrs-cli` feature adds a new way to integrate with Modal, add a corresponding ignored integration test in `crates/modalrs-cli/tests/` and make sure it passes through this suite command.",
            ],
        )
    )

    failures.extend(
        require_contains(
            REPO_ROOT / "Makefile",
            [
                "verify:",
                "pre-commit:",
                "integration:",
                "install-hooks:",
                "cargo test -p modalrs-cli --tests -- --ignored --nocapture",
                "git config core.hooksPath .githooks",
            ],
        )
    )

    failures.extend(
        require_contains(
            REPO_ROOT / ".githooks/pre-commit",
            [
                "make pre-commit",
                "pre-commit hook requires 'make' on PATH",
            ],
        )
    )

    if failures:
        print("agent harness validation failed:", file=sys.stderr)
        for failure in failures:
            print(f"  - {failure}", file=sys.stderr)
        return 1

    print("agent harness validation passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
