from concurrent.futures import wait
from concurrent.futures.thread import ThreadPoolExecutor
import os
import pathlib
import posixpath
import re
import shlex
import shutil
import tarfile
import tempfile
from typing_extensions import Literal
import urllib.request
from . import image as img
import modal

_app: modal.App | None = None


def _get_app() -> modal.App:
    global _app
    if _app is None:
        _app = modal.App.lookup("modalpy", create_if_missing=True)
    return _app


def get_secrets(
    agent: Literal["codex", "claude_code", "gemini", "opencode", "cursor_agent"],
    modal_secret_names: list[str] | None = None,
    local_secret_keys: list[str] | None = None,
):
    secrets = []
    if (
        modal.is_local()
        and local_secret_keys is not None
        and len(local_secret_keys) > 0
    ):
        secrets.append(modal.Secret.from_local_environ(local_secret_keys))
        return secrets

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
        case "cursor_agent":
            secrets.extend([modal.Secret.from_name("cursor-agent")])

    return secrets


def copy_auth_files_to_sandbox(
    sb: modal.Sandbox,
    agent: Literal["codex", "claude_code", "gemini", "opencode", "cursor_agent"],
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
        case "cursor_agent":
            # Cursor agent auth files - to be determined
            pass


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
                email = {user_email}

                [safe]
                directory = *"""
            )
        return True
    except Exception as e:
        print(f"[WARNING] failed to setup git identity: {e}")
        return False


_VALID_ENV_KEY = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*[A-Za-z0-9_*?]*$")


def _split_csv(value: str | list[str] | tuple[str, ...] | None) -> list[str]:
    if value is None:
        return []
    if isinstance(value, (list, tuple)):
        items = value
    else:
        items = str(value).split(",")
    return [item.strip() for item in items if item and str(item).strip()]


def _read_pubkey_paths(paths: list[str]) -> list[str]:
    pubkeys: list[str] = []
    missing: list[str] = []
    for path in paths:
        expanded = os.path.expanduser(path)
        try:
            with open(expanded, "r", encoding="utf-8") as handle:
                pubkeys.append(handle.read())
        except FileNotFoundError:
            missing.append(expanded)
    if missing and not pubkeys:
        raise FileNotFoundError(
            f"SSH public key file(s) not found: {', '.join(missing)}"
        )
    if missing:
        print(f"[WARNING] SSH public key file(s) not found: {', '.join(missing)}")
    return pubkeys


def _read_pubkey_urls(urls: list[str]) -> list[str]:
    pubkeys: list[str] = []
    for url in urls:
        with urllib.request.urlopen(url) as response:
            pubkeys.append(response.read().decode("utf-8"))
    return pubkeys


def _normalize_pubkeys(pubkeys: list[str]) -> list[str]:
    lines: list[str] = []
    for chunk in pubkeys:
        for line in chunk.splitlines():
            stripped = line.strip()
            if stripped:
                lines.append(stripped)
    seen: set[str] = set()
    deduped: list[str] = []
    for line in lines:
        if line not in seen:
            deduped.append(line)
            seen.add(line)
    return deduped


def _filter_env_keys(env_keys: list[str]) -> list[str]:
    filtered: list[str] = []
    seen: set[str] = set()
    for key in env_keys:
        if not key:
            continue
        if not _VALID_ENV_KEY.match(key):
            continue
        if key not in seen:
            filtered.append(key)
            seen.add(key)
    return filtered


def setup_and_start_ssh_tunnel(
    sandbox_id: str,
    env_keys: str | None = None,
    ssh_pubkey_paths: str | None = None,
    ssh_pubkey_urls: str | None = None,
):
    ssh_pubkey_paths_list = _split_csv(ssh_pubkey_paths)
    ssh_pubkey_urls_list = _split_csv(ssh_pubkey_urls)
    env_keys_list = _split_csv(env_keys)
    if not ssh_pubkey_paths_list and not ssh_pubkey_urls_list:
        ssh_pubkey_paths_list = [os.path.expanduser("~/.ssh/id_ed25519.pub")]

    pubkey_sources: list[str] = []
    if ssh_pubkey_paths_list:
        print(f"[INFO] Reading SSH public keys from paths: {ssh_pubkey_paths_list}")
        pubkey_sources.extend(_read_pubkey_paths(ssh_pubkey_paths_list))
    if ssh_pubkey_urls_list:
        print(f"[INFO] Reading SSH public keys from URLs: {ssh_pubkey_urls_list}")
        pubkey_sources.extend(_read_pubkey_urls(ssh_pubkey_urls_list))

    pubkeys = _normalize_pubkeys(pubkey_sources)
    if not pubkeys:
        raise ValueError(
            "No SSH public keys found. Provide --ssh-pubkey-paths or --ssh-pubkey-urls."
        )

    sb = modal.Sandbox.from_id(sandbox_id=sandbox_id)
    sb.exec("mkdir", "-p", "/root/.ssh").wait()
    with sb.open("/root/.ssh/authorized_keys", "w+") as f:
        f.write("\n".join(pubkeys) + "\n")
    sb.exec("chmod", "700", "/root/.ssh").wait()
    sb.exec("chmod", "600", "/root/.ssh/authorized_keys").wait()
    sb.exec("mkdir", "-p", "/run/sshd").wait()
    sb.exec("ssh-keygen", "-A").wait()
    print(f"[INFO] SSH public keys setup complete for sandbox {sb.object_id}")

    filtered_env_keys = _filter_env_keys(env_keys_list)
    sshd_args = ["/usr/sbin/sshd", "-e"]
    if filtered_env_keys:
        sshd_args.extend(["-o", f"AcceptEnv={' '.join(filtered_env_keys)}"])
    sshd_args.extend(
        [
            "-o",
            "PasswordAuthentication=no",
            "-o",
            "KbdInteractiveAuthentication=no",
            "-o",
            "ChallengeResponseAuthentication=no",
            "-o",
            "UsePAM=no",
        ]
    )
    sb.exec(*sshd_args).wait()
    print(f"[INFO] SSH tunnel started for sandbox {sb.object_id}")

    if 22 in (tunnels := sb.tunnels()):
        host, port = tunnels[22].unencrypted_host, tunnels[22].unencrypted_port
        if not host or not port:
            return {
                "error": f"SSH tunnel for sandbox {sb.object_id} is not unencrypted.",
                "action": "Ensure that port 22 was exposed as an unencrypted port when creating the sandbox.",
                "status": "error",
            }
        ssh_command_parts = ["ssh", "-o", "StrictHostKeyChecking=accept-new"]
        for key in filtered_env_keys:
            ssh_command_parts.extend(["-o", f"SendEnv={key}"])
        ssh_command_parts.extend([f"root@{host}", "-p", str(port)])
        return {
            "host": host,
            "port": port,
            "user": "root",
            "ssh_command": shlex.join(ssh_command_parts),
        }
    else:
        return {
            "error": f"No SSH tunnel found for sandbox {sb.object_id}",
            "action": "Ensure that port 22 was exposed as an unencrypted port when creating the sandbox.",
            "status": "error",
        }


def list_sandboxes():
    print("[INFO] Listing sandboxes...")
    return {
        "sandboxes": list(
            map(
                lambda s: {
                    "id": s.object_id,
                    "name": s._name if "_name" in s.__dict__ else None,
                },
                modal.Sandbox.list(app_id=_get_app().app_id),
            )
        )
    }


def create(
    agent: Literal["codex", "claude_code", "gemini", "opencode", "cursor_agent"],
    modal_secret_names: list[str] | None = None,
    local_secret_keys: list[str] | None = None,
    timeout: int = 86400,
    idle_timeout: int = 86400,
    volumes: dict[str, modal.Volume] = dict(),
    copy_cwd: bool = True,
    setup_git: bool = True,
):
    """
    NOTE: `git` setup reads from local git config (user.name, user.email)
    """
    with modal.enable_output():
        image = img.__dict__[f"get_{agent}_image"]()
        sb = modal.Sandbox.create(
            app=_get_app(),
            image=image,
            secrets=get_secrets(
                agent=agent,
                modal_secret_names=modal_secret_names,
                local_secret_keys=local_secret_keys,
            ),
            timeout=timeout,
            idle_timeout=idle_timeout,
            volumes=volumes,
            unencrypted_ports=[22],
            encrypted_ports=[3000, 4096, 5173, 8000, 8080, 8081],
            env={"IS_SANDBOX": "1", "HOME": "/root"},
        )
        with ThreadPoolExecutor(
            max_workers=max((os.cpu_count() or 1) * 2, 4)
        ) as executor:
            futures = []
            futures.append(executor.submit(copy_auth_files_to_sandbox, sb, agent))
            if copy_cwd:
                futures.append(
                    executor.submit(
                        copy_files_to_sandbox, sb, pathlib.Path.cwd(), "/workdir"
                    )
                )
            if setup_git:
                futures.append(executor.submit(setup_git_identity, sb))
            wait(futures)

        return sb


def from_id(sandbox_id: str):
    with modal.enable_output():
        sb = modal.Sandbox.from_id(sandbox_id=sandbox_id)
        return sb


def terminate_all(dry_run: bool = False):
    with modal.enable_output():
        sandboxes = list(modal.Sandbox.list(app_id=_get_app().app_id))
        if dry_run:
            print(f"[INFO] Would terminate {len(sandboxes)} sandboxes:")
            for sb in sandboxes:
                print(f"  - {sb.object_id}")
            return {
                "sandboxes": list(map(lambda sb: sb.object_id, sandboxes)),
                "status": "up",
                "mode": "dry_run",
            }

        for sb in sandboxes:
            print(f"[INFO] Terminating sandbox {sb.object_id}...")
            sb.terminate()
        return {
            "sandboxes": list(map(lambda sb: sb.object_id, sandboxes)),
            "status": "terminated",
            "mode": "terminate",
        }


def terminate(sandbox_id: str, dry_run: bool = False):
    with modal.enable_output():
        try:
            sb = modal.Sandbox.from_id(sandbox_id=sandbox_id)
            sb.terminate()
            return {
                "sandbox_id": sandbox_id,
                "status": "terminated",
                "mode": "terminate",
            }
        except Exception as e:
            return {
                "sandbox_id": sandbox_id,
                "status": "error",
                "mode": "terminate",
                "error": str(e),
            }


def copy_file_to_sandbox(sb: modal.Sandbox, local_path: str, remote_path: str):
    sb.mkdir(posixpath.dirname(remote_path), parents=True)
    with open(local_path, "rb") as src, sb.open(remote_path, "wb+") as dest:
        shutil.copyfileobj(src, dest)


def copy_directory_to_sandbox(sb: modal.Sandbox, local_path: str, remote_path: str):
    copy_files_to_sandbox(sb, local_path, remote_path)


def create_git_tarball(local_git_dir: pathlib.Path) -> str:
    """
    Create a tarball of the .git directory. Returns the path to the temp tarball.
    Caller is responsible for cleanup.
    """
    with tempfile.NamedTemporaryFile(suffix=".tar", delete=False) as tmp:
        tmp_path = tmp.name
    with tarfile.open(tmp_path, "w") as tar:
        tar.add(local_git_dir, arcname=".git")
    return tmp_path


def upload_and_extract_git_tarball(
    sb: modal.Sandbox, tarball_path: str, remote_path: str
):
    """
    Upload a .git tarball to sandbox and extract it.
    """
    try:
        sb.mkdir(remote_path, parents=True)
        remote_tar = posixpath.join(remote_path, ".git.tar")
        copy_file_to_sandbox(sb, tarball_path, remote_tar)
        sb.exec("tar", "-xf", remote_tar, "-C", remote_path).wait()
        sb.exec("rm", "-f", remote_tar).wait()
    finally:
        os.unlink(tarball_path)


def copy_files_to_sandbox(sb: modal.Sandbox, local_path: str, remote_path: str):
    local_root = pathlib.Path(local_path)
    git_dir = local_root / ".git"
    has_git = git_dir.exists() and git_dir.is_dir()

    # Collect files to copy (excluding .git, handled separately via tar)
    files_to_copy = [
        (local_root / rel_path, posixpath.join(remote_path, rel_path.as_posix()))
        for rel_path in filter_out_gitignore(local_root, include_git=False)
    ]

    with ThreadPoolExecutor(max_workers=max((os.cpu_count() or 1) * 2, 4)) as executor:
        futures = []

        # Create git tarball in parallel with initial file copies
        git_tarball_future = None
        if has_git:
            git_tarball_future = executor.submit(create_git_tarball, git_dir)

        # Submit all file copy tasks
        for local_file, remote_file in files_to_copy:
            futures.append(
                executor.submit(copy_file_to_sandbox, sb, str(local_file), remote_file)
            )

        # Once tarball is ready, upload and extract (runs concurrently with file copies)
        if git_tarball_future is not None:
            tarball_path = git_tarball_future.result()
            futures.append(
                executor.submit(
                    upload_and_extract_git_tarball, sb, tarball_path, remote_path
                )
            )

        wait(futures)


def filter_out_gitignore(
    local_path: str | pathlib.Path,
    *,
    include_git: bool = True,
    respect_gitignore: bool = True,
) -> list[pathlib.Path]:
    import pathspec

    root = pathlib.Path(local_path)
    gitignore_path = root / ".gitignore"
    spec = None
    if respect_gitignore and gitignore_path.exists():
        with gitignore_path.open("r", encoding="utf-8") as handle:
            spec = pathspec.GitIgnoreSpec.from_lines(handle.readlines())

    def include_path(rel_path: pathlib.Path) -> bool:
        rel_posix = rel_path.as_posix()
        if rel_posix.startswith(".git/"):
            return include_git
        if spec is None:
            return True
        return not spec.match_file(rel_posix)

    included: list[pathlib.Path] = []
    for current_root, dirs, files in os.walk(root):
        current_root_path = pathlib.Path(current_root)
        rel_dir = current_root_path.relative_to(root)
        pruned_dirs: list[str] = []
        for dirname in dirs:
            rel_path = rel_dir / dirname
            rel_posix = rel_path.as_posix()
            if rel_posix == ".git":
                if include_git:
                    pruned_dirs.append(dirname)
                continue
            if spec is not None and spec.match_file(f"{rel_posix}/"):
                continue
            pruned_dirs.append(dirname)
        dirs[:] = pruned_dirs

        for filename in files:
            rel_path = rel_dir / filename
            if include_path(rel_path):
                included.append(rel_path)

    return included
