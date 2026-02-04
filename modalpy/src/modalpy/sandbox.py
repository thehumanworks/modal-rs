from concurrent.futures import wait
from concurrent.futures.thread import ThreadPoolExecutor
import os
import pathlib
from typing import cast
from typing_extensions import Literal
from . import image as img
import modal

app = modal.App.lookup("modalpy", create_if_missing=True)


def get_secrets(
    agent: Literal["codex", "claude_code", "gemini", "opencode"],
    modal_secret_names: list[str] | None = None,
    local_secret_keys: list[str] | None = None,
):
    secrets = []
    if (
        modal.is_local()
        and local_secret_keys is not None
        and len(local_secret_keys) > 0
    ):
        return secrets.extend([modal.Secret.from_local_environ(local_secret_keys)])

    if modal_secret_names is not None and len(modal_secret_names) > 0:
        secrets.extend([modal.Secret.from_name(name) for name in modal_secret_names])

    match agent:
        case "claude_code":
            secrets.extend(
                [
                    modal.Secret.from_name(
                        "claude-code", required_keys=["CLAUDE_CODE_OAUTH_TOKEN"]
                    )
                ]
            )
        case "opencode":
            secrets.extend([modal.Secret.from_name("opencode")])

    return secrets


def copy_auth_files_to_sandbox(
    sb: modal.Sandbox, agent: Literal["codex", "claude_code", "gemini", "opencode"]
):
    if not modal.is_local():
        return

    match agent:
        case "codex":
            copy_file_to_sandbox(
                sb, os.path.expanduser("~/.codex/auth.json"), "/root/.codex/auth.json"
            )
        case "claude_code":
            copy_file_to_sandbox(
                sb,
                os.path.expanduser("~/.claude/settings.json"),
                "/root/.claude/settings.json",
            )
        case "gemini":
            copy_file_to_sandbox(
                sb,
                os.path.expanduser("~/.gemini/oauth_creds.json"),
                "/root/.gemini/oauth_creds.json",
            )
            copy_file_to_sandbox(
                sb,
                os.path.expanduser("~/.gemini/settings.json"),
                "/root/.gemini/settings.json",
            )
        case "opencode":
            copy_file_to_sandbox(
                sb,
                os.path.expanduser("~/.local/share/opencode/auth.json"),
                "/root/.local/share/opencode/auth.json",
            )


def setup_git_identity(sb: modal.Sandbox):
    import git

    try:
        git_config = git.GitConfigParser()
        user_name, user_email = (
            git_config.get_value("user", "name"),
            git_config.get_value("user", "email"),
        )
        init_branch = git_config.get_value("init", "defaultBranch", "main")

        sb.exec("gh", "auth", "setup-git").wait()
        with sb.open("/root/.gitconfig", "w+") as f:
            f.write(
                f"""[init]
                defaultBranch = {init_branch}
                
                [user]
                name = {user_name}
                email = {user_email}"""
            )
        return True
    except Exception as e:
        print(f"[WARNING] failed to setup git identity: {e}")
        return False


def create(
    agent: Literal["codex", "claude_code", "gemini", "opencode"],
    modal_secret_names: list[str] | None = None,
    local_secret_keys: list[str] | None = None,
    with_cwd_copy: bool = True,
    with_git_setup: bool = True,
):
    """
    NOTE: `git` setup reads from local git config (user.name, user.email)
    """
    with modal.enable_output():
        image = img.__dict__[f"get_{agent}_image"]()
        sb = modal.Sandbox.create(
            app=app,
            image=image,
            secrets=get_secrets(
                agent=agent,
                modal_secret_names=modal_secret_names,
                local_secret_keys=local_secret_keys,
            ),
            timeout=86400,
            idle_timeout=3600,
            env={"IS_SANDBOX": "1", "HOME": "/root"},
        )
        with ThreadPoolExecutor(max_workers=max(os.cpu_count() - 1, 1)) as executor:
            futures = []
            futures.append(executor.submit(copy_auth_files_to_sandbox, sb, agent))
            if with_cwd_copy:
                futures.append(
                    executor.submit(
                        copy_files_to_sandbox, sb, pathlib.Path.cwd(), "/workdir"
                    )
                )
            if with_git_setup:
                futures.append(executor.submit(setup_git_identity, sb))
            wait(futures)

        return sb


def terminate(sandbox_id: str):
    with modal.enable_output():
        sb = modal.Sandbox.from_id(sandbox_id=sandbox_id)
        sb.terminate()


def copy_file_to_sandbox(sb: modal.Sandbox, local_path: str, remote_path: str):
    sb.mkdir(os.path.dirname(remote_path), parents=True)
    with sb.open(remote_path, "wb+") as f:
        f.write(open(local_path, "rb").read())


def copy_directory_to_sandbox(sb: modal.Sandbox, local_path: str, remote_path: str):
    sb.mkdir(os.path.dirname(remote_path), parents=True)
    with ThreadPoolExecutor(max_workers=max(os.cpu_count() - 1, 1)) as executor:
        futures = []
        for root, dirs, files in os.walk(local_path):
            for file in files:
                futures.append(
                    executor.submit(
                        copy_file_to_sandbox,
                        sb,
                        os.path.join(root, file),
                        os.path.join(remote_path, file),
                    )
                )
            for dir in dirs:
                copy_directory_to_sandbox(
                    sb, os.path.join(root, dir), os.path.join(remote_path, dir)
                )
    wait(futures)


def copy_files_to_sandbox(sb: modal.Sandbox, local_path: str, remote_path: str):
    with ThreadPoolExecutor(max_workers=max(os.cpu_count() - 1, 1)) as executor:
        futures = []
        for file in filter_out_gitignore(local_path):
            futures.append(
                executor.submit(
                    copy_file_to_sandbox, sb, file, os.path.join(remote_path, file)
                )
            )
        wait(futures)


def filter_out_gitignore(local_path: str):
    import pathspec

    gitignore_path = os.path.join(pathlib.Path.cwd(), ".gitignore")
    if not os.path.exists(gitignore_path):
        return cast(list[str], [])

    spec = pathspec.GitIgnoreSpec.from_lines(open(gitignore_path).readlines())
    with ThreadPoolExecutor(max_workers=max(os.cpu_count() - 1, 1)) as executor:
        futures = []
        for root, dirs, files in os.walk(local_path):
            for file in files:
                futures.append(
                    executor.submit(spec.match_file, os.path.join(root, file))
                )
        wait(futures)
        return [file for file, result in zip(files, futures) if not result.result()]
