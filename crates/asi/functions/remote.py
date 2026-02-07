import shlex
from typing import List, Literal
import modal

app = modal.App(name="asi")


def _extract_secrets_from_keys(secret_names: str | None) -> List[modal.Secret]:
    if not secret_names:
        return []
    return [modal.Secret.from_name(name) for name in secret_names.split(",")]


def _process_env_vars(env_vars: str | None) -> dict[str, str | None] | None:
    if not env_vars:
        return None
    return {key: value for key, value in [e.split("=") for e in env_vars.split(",")]}


@app.function()
def exec(
    sandbox_id: str,
    cmd: str,
    env: str | None = None,
    secrets: str | None = None,
    pty: bool = False,
    timeout: int = 3600,
    workdir: str = "/workdir",
):
    """
    Execute a command in a sandbox.

    Args:
        sandbox_id: The ID of the sandbox to execute the command in.
        cmd: The command to execute. Will be shell-split.
        env: Environment variables to set. Format: "KEY=VALUE,KEY2=VALUE2".
        secrets: Secret names to extract. Must map to Modal secret names. Format: "KEY,KEY2".
        pty: Whether to use a PTY. Default: False.
        timeout: The timeout in seconds. Default: 3600.
        workdir: The working directory to execute the command in. Default: "/workdir".
    """
    sb = modal.Sandbox.from_id(sandbox_id)
    result = sb.exec(
        *shlex.split(cmd),
        timeout=timeout,
        env=_process_env_vars(env),
        secrets=_extract_secrets_from_keys(secrets),
        pty=pty,
        workdir=workdir,
    )
    stdout, stderr = result.stdout.read(), result.stderr.read()
    result.wait()

    return stdout if result.returncode == 0 else stderr


def _build_codex_command(
    prompt: str,
    model: str = "gpt-5.3-codex",
    reasoning_effort: str = "xhigh",
    developer_instructions: str | None = None,
    yolo: bool = True,
    json: bool = True,
    continue_last: bool = False,
    continue_session_id: str | None = None,
) -> list[str]:
    command = [
        "codex",
        "exec",
        "--skip-git-repo-check",
        "-c",
        f"model_reasoning_effort={reasoning_effort.lower().strip()}",
        "--model",
        model.lower().strip(),
    ]
    if yolo:
        command.append("--yolo")
    if json:
        command.append("--json")
    if developer_instructions:
        command.extend(["-c", f"developer_instructions='{developer_instructions}'"])

    command.append(prompt)
    if continue_last:
        command.extend(["resume", "--last"])
    elif continue_session_id:
        command.extend(["resume", continue_session_id])

    return command


def _build_claude_command(
    prompt: str,
    model: str = "opus",
    yolo: bool = True,
    append_system_prompt: str | None = None,
    output_format: str = "stream-json",
    continue_last: bool = False,
    continue_session_id: str | None = None,
) -> list[str]:
    command = [
        "claude",
        "--model",
        model.strip().lower() or "opus",
        "--output-format",
        output_format.strip().lower() or "stream-json",
    ]
    if yolo:
        command.append("--dangerously-skip-permissions")
    if output_format != "stream-json":
        command.append("--verbose")
    if append_system_prompt:
        command.extend(["--append-system-prompt", append_system_prompt])
    if continue_last:
        command.append("-c")
    elif continue_session_id:
        command.extend(["--resume", continue_session_id])

    command.extend(["-p", prompt])
    return command


@app.function()
def codex_exec(
    sandbox_id: str,
    prompt: str,
    model: str = "gpt-5.3-codex",
    reasoning_effort: str = "xhigh",
    developer_instructions: str | None = None,
    yolo: bool = True,
    json: bool = True,
    continue_last: bool = False,
    continue_session_id: str | None = None,
    timeout: int = 7200,
    workdir: str = "/workdir",
    env: str | None = None,
    secrets: str | None = None,
    pty: bool = False,
):
    sb = modal.Sandbox.from_id(sandbox_id)
    codex_command = _build_codex_command(
        prompt,
        model,
        reasoning_effort,
        developer_instructions,
        yolo,
        json,
        continue_last,
        continue_session_id,
    )
    p = sb.exec(
        *codex_command,
        timeout=timeout,
        env=_process_env_vars(env),
        secrets=_extract_secrets_from_keys(secrets),
        workdir=workdir,
        pty=pty,
    )
    content = ""
    for line in p.stdout:
        content += line
    p.wait()

    if p.returncode == 0:
        return content
    else:
        return p.stderr.read()


@app.function()
def codex_stream(
    sandbox_id: str,
    prompt: str,
    model: str = "gpt-5.3-codex",
    reasoning_effort: str = "xhigh",
    developer_instructions: str | None = None,
    yolo: bool = True,
    json: bool = True,
    continue_last: bool = False,
    continue_session_id: str | None = None,
    timeout: int = 7200,
    workdir: str = "/workdir",
    env: str | None = None,
    secrets: str | None = None,
    pty: bool = False,
):
    sb = modal.Sandbox.from_id(sandbox_id)
    codex_command = _build_codex_command(
        prompt,
        model,
        reasoning_effort,
        developer_instructions,
        yolo,
        json,
        continue_last,
        continue_session_id,
    )
    p = sb.exec(
        *codex_command,
        timeout=timeout,
        env=_process_env_vars(env),
        secrets=_extract_secrets_from_keys(secrets),
        workdir=workdir,
        pty=pty,
    )
    yield from p.stdout
    p.wait()

    if p.returncode != 0:
        yield p.stderr.read()
    yield None


def _validate_output_format(output_format: Literal["stream-json", "text", "json"]):
    if (out := output_format.strip().lower()) not in ["stream-json", "text", "json"]:
        raise ValueError(f"Invalid output format: {out}")
    return out


@app.function()
def claude_exec(
    sandbox_id: str,
    prompt: str,
    model: str = "opus",
    yolo: bool = True,
    append_system_prompt: str | None = None,
    output_format: str = "stream-json",
    continue_last: bool = False,
    continue_session_id: str | None = None,
    timeout: int = 7200,
    workdir: str = "/workdir",
    env: str | None = None,
    secrets: str | None = None,
):
    sb = modal.Sandbox.from_id(sandbox_id)
    claude_command = _build_claude_command(
        prompt=prompt,
        model=model,
        yolo=yolo,
        append_system_prompt=append_system_prompt,
        output_format=_validate_output_format(output_format),
        continue_last=continue_last,
        continue_session_id=continue_session_id,
    )
    p = sb.exec(
        *claude_command,
        timeout=timeout,
        env={**_process_env_vars(env), "IS_SANDBOX": "1"},
        secrets=_extract_secrets_from_keys(secrets),
        workdir=workdir,
        pty=True,
    )
    content = ""
    for line in p.stdout:
        content += line
    p.wait()

    if p.returncode == 0:
        return content
    else:
        return p.stderr.read()


@app.function()
def claude_stream(
    sandbox_id: str,
    prompt: str,
    model: str = "opus",
    yolo: bool = True,
    append_system_prompt: str | None = None,
    output_format: str = "stream-json",
    continue_last: bool = False,
    continue_session_id: str | None = None,
    timeout: int = 7200,
    workdir: str = "/workdir",
    env: str | None = None,
    secrets: str | None = None,
):
    sb = modal.Sandbox.from_id(sandbox_id)
    claude_command = _build_claude_command(
        prompt=prompt,
        model=model,
        yolo=yolo,
        append_system_prompt=append_system_prompt,
        output_format=_validate_output_format(output_format),
        continue_last=continue_last,
        continue_session_id=continue_session_id,
    )
    p = sb.exec(
        *claude_command,
        timeout=timeout,
        env={**_process_env_vars(env), "IS_SANDBOX": "1"},
        secrets=_extract_secrets_from_keys(secrets),
        workdir=workdir,
        pty=True,
    )
    content = ""
    for line in p.stdout:
        content += line
    p.wait()

    if p.returncode == 0:
        return content
    else:
        return p.stderr.read()
