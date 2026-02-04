from __future__ import annotations

from pathlib import Path
import typer

from . import sandbox

DEFAULT_WORKDIR = "/workdir"


def _normalize_remote_path(path: str | None) -> str:
    if path is None or path == ".":
        return DEFAULT_WORKDIR
    if path.startswith("/"):
        return path
    return f"{DEFAULT_WORKDIR}/{path}"


def _format_alias(name: str, sandbox_id: str) -> str:
    return f"{name}-{sandbox_id}"


def _build_codex_command(
    prompt: str,
    model: str,
    reasoning_effort: str,
    resume: str | None,
) -> list[str]:
    cmd = [
        "codex",
        "exec",
        "--skip-git-repo-check",
        "--yolo",
        "--model",
        model,
        "-c",
        f"model_reasoning_effort={reasoning_effort}",
        "--json",
        prompt,
    ]
    if resume is not None:
        cmd.extend(["--resume", resume])
    return cmd


def _collect_local_files(
    root: Path,
    *,
    include_git: bool,
    respect_gitignore: bool,
    use_git: bool,
) -> list[Path]:
    if use_git:
        # Placeholder: fallback to filesystem traversal for now.
        pass
    rel_paths = sandbox.filter_out_gitignore(
        root, include_git=include_git, respect_gitignore=respect_gitignore
    )
    return [root / rel_path for rel_path in rel_paths]


CLI = typer.Typer(add_completion=False)


if __name__ == "__main__":
    CLI()
