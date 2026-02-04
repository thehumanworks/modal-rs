import json
from modal.container_process import ContainerProcess
import modal
from modalpy.image import (
    build_claude_code_image,
    build_codex_image,
    build_cursor_agent_image,
)
from . import sandbox


def create_codex_sandbox(
    timeout: int = 86400,
    idle_timeout: int = 86400,
    volume: list[str] | None = None,
    copy_cwd: bool = True,
    setup_git: bool = True,
):
    """
    Args:
        timeout: The timeout for the sandbox in seconds.
        idle_timeout: The idle timeout for the sandbox in seconds.
        volume: The volumes to mount to the sandbox. Defined as a repeatable argument to the CLI behind the flag --volume, where each value is structured as "{{VOLUME_NAME}}:{{MOUNT_PATH}}".
        copy_cwd: Whether to copy the current directory to the sandbox.
        setup_git: Whether to setup git in the sandbox.
    """
    with modal.enable_output():
        try:
            volumes = dict()
            if volume is not None and len(volume) > 0:
                vols = [
                    vol.split(":")
                    for vol in volume
                    if volume is not None and len(volume) > 0
                ]
                volumes = {
                    mp: modal.Volume.from_name(v, create_if_missing=True, version=2)
                    for (v, mp) in vols.split(":")
                }

            sb = sandbox.create(
                agent="codex",
                modal_secret_names=["github"],
                copy_cwd=copy_cwd,
                setup_git=setup_git,
                timeout=timeout,
                idle_timeout=idle_timeout,
                volumes=volumes,
            )
            return {"sandbox_id": sb.object_id, "status": "created"}
        except Exception as e:
            return {"error": str(e)}


def create_claude_code_sandbox(
    timeout: int = 86400,
    idle_timeout: int = 86400,
    volume: list[str] | None = None,
    copy_cwd: bool = True,
    setup_git: bool = True,
):
    """
    Args:
        timeout: The timeout for the sandbox in seconds.
        idle_timeout: The idle timeout for the sandbox in seconds.
        volume: The volumes to mount to the sandbox. Defined as a repeatable argument to the CLI behind the flag --volume, where each value is structured as "{{VOLUME_NAME}}:{{MOUNT_PATH}}".
        copy_cwd: Whether to copy the current directory to the sandbox.
        setup_git: Whether to setup git in the sandbox.
    """
    with modal.enable_output():
        try:
            volumes = (
                [
                    {
                        mp: modal.Volume.from_name(v, create_if_missing=True, version=2)
                        for (v, mp) in vol.split(":")
                    }
                    for vol in volume
                ]
                if volume is not None and len(volume) > 0
                else None
            )
            sb = sandbox.create(
                agent="claude_code",
                modal_secret_names=["github", "claude-code"],
                copy_cwd=copy_cwd,
                setup_git=setup_git,
                timeout=timeout,
                idle_timeout=idle_timeout,
                volumes=volumes,
            )
            return {"sandbox_id": sb.object_id, "status": "created"}
        except Exception as e:
            return {"error": str(e)}


def create_cursor_agent_sandbox(
    timeout: int = 86400,
    idle_timeout: int = 86400,
    volume: list[str] | None = None,
    copy_cwd: bool = True,
    setup_git: bool = True,
):
    """
    Args:
        timeout: The timeout for the sandbox in seconds.
        idle_timeout: The idle timeout for the sandbox in seconds.
        volume: The volumes to mount to the sandbox. Defined as a repeatable argument to the CLI behind the flag --volume, where each value is structured as "{{VOLUME_NAME}}:{{MOUNT_PATH}}".
        copy_cwd: Whether to copy the current directory to the sandbox.
        setup_git: Whether to setup git in the sandbox.
    """
    with modal.enable_output():
        try:
            volumes = (
                [
                    {
                        mp: modal.Volume.from_name(v, create_if_missing=True, version=2)
                        for (v, mp) in vol.split(":")
                    }
                    for vol in volume
                ]
                if volume is not None and len(volume) > 0
                else None
            )
            sb = sandbox.create(
                agent="cursor_agent",
                modal_secret_names=["github", "cursor-agent"],
                copy_cwd=copy_cwd,
                setup_git=setup_git,
                timeout=timeout,
                idle_timeout=idle_timeout,
                volumes=volumes,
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


def _build_cursor_agent_command(
    prompt: str,
    mode: str | None = None,
    model: str = "composer-1",
    continue_last: bool = False,
    resume_session_id: str | None = None,
):
    """
    Args:
        prompt: The prompt to send to the cursor agent.
        mode: The mode to use for the cursor agent. Can be 'plan', 'ask' or None for agent execution.
        model: The model to use for the cursor agent.
        continue_last: Whether to continue the last session.
        resume_session_id: The session ID to resume.
    """
    cursor_agent_command = [
        "agent",
        "-f",
        "--approve-mcps",
        "--model",
        model,
        "--output-format",
        "stream-json",
    ]
    if mode is not None:
        if mode not in ["plan", "ask"]:
            raise ValueError(f"Invalid mode: {mode}")
        cursor_agent_command.extend(["--mode", mode])
    if continue_last:
        cursor_agent_command.append("--continue")
    elif resume_session_id is not None:
        cursor_agent_command.extend(["--resume", resume_session_id])
    return cursor_agent_command


def exec_cursor_agent(
    sandbox_id: str,
    prompt: str,
    model: str = "composer-1",
    mode: str | None = None,
    continue_last: bool = False,
    resume_session_id: str | None = None,
):
    with modal.enable_output():
        try:
            sb = sandbox.from_id(sandbox_id)
            p = sb.exec(
                *_build_cursor_agent_command(
                    prompt, mode, model, continue_last, resume_session_id
                ),
                workdir="/workdir",
                timeout=3600,
                env={"IS_SANDBOX": "1"},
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


def stream_cursor_agent(
    sandbox_id: str,
    prompt: str,
    model: str = "composer-1",
    mode: str | None = None,
    continue_last: bool = False,
    resume_session_id: str | None = None,
):
    with modal.enable_output():
        try:
            sb = sandbox.from_id(sandbox_id)
            p = sb.exec(
                *_build_cursor_agent_command(
                    prompt, mode, model, continue_last, resume_session_id
                ),
                workdir="/workdir",
                timeout=3600,
                env={"IS_SANDBOX": "1"},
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
    from . import fire_utils

    fire_utils.Fire(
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
            "cursor": {
                "up": create_cursor_agent_sandbox,
                "exec": exec_cursor_agent,
                "stream": stream_cursor_agent,
                "rebuild": lambda: {
                    "image_id": build_cursor_agent_image(force_build=True).object_id
                },
            },
            "down": terminate_one_or_many_sandboxes,
            "ssh": sandbox.setup_and_start_ssh_tunnel,
            "list": sandbox.list_sandboxes,
        }
    )


if __name__ == "__main__":
    main()
