import json
from modal.container_process import ContainerProcess
import modal
from modalpy.image import build_claude_code_image, build_codex_image
from . import sandbox


def create_codex_sandbox():
    with modal.enable_output():
        try:
            sb = sandbox.create(
                agent="codex",
                modal_secret_names=["github"],
                with_cwd_copy=True,
                with_git_setup=True,
            )
            return {"sandbox_id": sb.object_id, "status": "created"}
        except Exception as e:
            return {"error": str(e)}


def create_claude_code_sandbox():
    with modal.enable_output():
        try:
            sb = sandbox.create(
                agent="claude_code",
                modal_secret_names=["github", "claude-code"],
                with_cwd_copy=True,
                with_git_setup=True,
            )
            return {"sandbox_id": sb.object_id, "status": "created"}
        except Exception as e:
            return {"error": str(e)}


def terminate_sandbox(sandbox_id: str):
    with modal.enable_output():
        try:
            sandbox.terminate(sandbox_id)
            return {"sandbox_id": sandbox_id, "status": "terminated"}
        except Exception as e:
            return {"error": str(e)}


def terminate_all_sandboxes(dry_run: bool = False):
    with modal.enable_output():
        try:
            return sandbox.terminate_all(dry_run=dry_run)
        except Exception as e:
            return {"error": str(e)}


def terminate_one_or_many_sandboxes(
    terminate_all: bool = False, sandbox_id: str | None = None, dry_run: bool = False
):
    with modal.enable_output():
        try:
            if terminate_all:
                return sandbox.terminate_all(dry_run=dry_run)
            elif sandbox_id is not None:
                return sandbox.terminate(sandbox_id=sandbox_id, dry_run=dry_run)
            else:
                return {"error": "Either terminate_all or sandbox_id must be provided"}
        except Exception as e:
            return {"error": str(e)}


def _build_claude_code_command(
    prompt: str,
    model: str = "opus",
    append_system_prompt: str | None = None,
    continue_last: bool = False,
    resume_session_id: str | None = None,
):
    claude_code_command = [
        "claude",
        "--dangerously-skip-permissions",
        "--model",
        model,
        "--output-format",
        "stream-json",
        "--verbose",
    ]
    if append_system_prompt is not None:
        claude_code_command.extend(["--append-system-prompt", append_system_prompt])
    if continue_last:
        claude_code_command.append("-c")
    if resume_session_id is not None:
        claude_code_command.extend(["--resume", resume_session_id])
    claude_code_command.extend(["-p", prompt])
    return claude_code_command


def exec_claude_code(
    sandbox_id: str,
    prompt: str,
    model: str = "opus",
    append_system_prompt: str | None = None,
    continue_last: bool = False,
    resume_session_id: str | None = None,
):
    with modal.enable_output():
        try:
            sb = sandbox.from_id(sandbox_id)
            p: ContainerProcess[str] = sb.exec(
                *_build_claude_code_command(
                    prompt,
                    model,
                    append_system_prompt,
                    continue_last,
                    resume_session_id,
                ),
                workdir="/workdir",
                timeout=3600,
                env={"IS_SANDBOX": "1"},
                pty=True,
            )
            messages = []
            for line in p.stdout:
                messages.append(json.loads(line))
            p.wait()
            if p.returncode != 0:
                error = p.stderr.read()
                raise Exception(f"[ERROR]: {error}")
            return messages
        except Exception as e:
            return {"error": str(e)}


def stream_claude_code(
    sandbox_id: str,
    prompt: str,
    model: str = "opus",
    append_system_prompt: str | None = None,
    continue_last: bool = False,
    resume_session_id: str | None = None,
):
    with modal.enable_output():
        try:
            sb = sandbox.from_id(sandbox_id)
            p: ContainerProcess[str] = sb.exec(
                *_build_claude_code_command(
                    prompt,
                    model,
                    append_system_prompt,
                    continue_last,
                    resume_session_id,
                ),
                workdir="/workdir",
                timeout=3600,
                env={"IS_SANDBOX": "1"},
                pty=True,
            )
            for line in p.stdout:
                yield line
            p.wait()
            if p.returncode != 0:
                error = p.stderr.read()
                raise Exception(f"[ERROR]: {error}")
            return
        except Exception as e:
            return {"error": str(e)}


def exec_codex(
    sandbox_id: str,
    prompt: str,
    model: str = "gpt-5.2-codex",
    reasoning_effort: str = "xhigh",
    continue_last: bool = False,
    resume_session_id: str | None = None,
):
    with modal.enable_output():
        try:
            sb = sandbox.from_id(sandbox_id)
            codex_command = [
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

            if continue_last:
                codex_command.extend(["resume", "--last"])
            elif resume_session_id is not None:
                codex_command.extend(["resume", resume_session_id])

            p = sb.exec(
                *codex_command,
                workdir="/workdir",
                timeout=3600,
            )
            messages = []
            for line in p.stdout:
                messages.append(json.loads(line))
            p.wait()
            if p.returncode != 0:
                error = p.stderr.read()
                raise Exception(f"[ERROR]: {error}")
            return messages
        except modal.exception.NotFoundError as e:
            return {"error": str(e)}
        except Exception as e:
            return {"error": str(e)}


def stream_codex(
    sandbox_id: str,
    prompt: str,
    model: str = "gpt-5.2-codex",
    reasoning_effort: str = "xhigh",
    continue_last: bool = False,
    resume_session_id: str | None = None,
):
    with modal.enable_output():
        try:
            sb = sandbox.from_id(sandbox_id)
            codex_command = [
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
            if continue_last:
                codex_command.extend(["resume", "--last"])
            elif resume_session_id is not None:
                codex_command.extend(["resume", resume_session_id])
            p = sb.exec(
                *codex_command,
                workdir="/workdir",
                timeout=3600,
            )
            for line in p.stdout:
                yield line
            p.wait()
            if p.returncode != 0:
                error = p.stderr.read()
                raise Exception(f"[ERROR]: {error}")
            return
        except modal.exception.NotFoundError as e:
            return {"error": str(e)}
        except Exception as e:
            return {"error": str(e)}


def main():
    import os

    os.environ["PAGER"] = "cat"
    import fire

    fire.Fire(
        {
            "codex": {
                "up": create_codex_sandbox,
                "exec": exec_codex,
                "stream": stream_codex,
                "rebuild": lambda: {
                    "image_id": build_codex_image(force_build=True).object_id
                },
            },
            "claude": {
                "up": create_claude_code_sandbox,
                "exec": exec_claude_code,
                "stream": stream_claude_code,
                "rebuild": lambda: {
                    "image_id": build_claude_code_image(force_build=True).object_id
                },
            },
            "down": terminate_one_or_many_sandboxes,
        }
    )


if __name__ == "__main__":
    main()
