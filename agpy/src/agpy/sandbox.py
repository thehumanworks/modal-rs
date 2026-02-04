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
import uuid
from typing_extensions import Literal
import urllib.request
from . import image as img
import modal

_app: modal.App | None = None


def _get_app() -> modal.App:
    global _app
    if _app is None:
        _app = modal.App.lookup("agi", create_if_missing=True)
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


def get_local_git_branch() -> str | None:
    """Get the current branch name from the local git repository."""
    import git

    try:
        repo = git.Repo(pathlib.Path.cwd(), search_parent_directories=True)
        return repo.active_branch.name
    except Exception:
        return None


def get_local_git_remote_url() -> str | None:
    """Get the remote URL from the local git repository (prefers 'origin')."""
    import git

    try:
        repo = git.Repo(pathlib.Path.cwd(), search_parent_directories=True)
        if "origin" in [r.name for r in repo.remotes]:
            return repo.remotes.origin.url
        elif repo.remotes:
            return repo.remotes[0].url
        return None
    except Exception:
        return None


def _normalize_git_repo(repo: str) -> tuple[str, bool]:
    """
    Normalize a git repository reference to a clone-able format.

    Args:
        repo: Either a full URL (https://, git@) or shorthand (owner/repo).

    Returns:
        Tuple of (normalized_repo, is_shorthand) where is_shorthand indicates
        if the input was in owner/repo format (should use gh clone).
    """
    # Check if it's already a full URL
    if repo.startswith(("https://", "http://", "git@", "ssh://")):
        return repo, False

    # Check if it looks like owner/repo format (no protocol, contains exactly one /)
    parts = repo.split("/")
    if len(parts) == 2 and all(p and not p.startswith(".") for p in parts):
        # It's shorthand format like "owner/repo"
        return repo, True

    # Assume it's a URL or path that git can handle
    return repo, False


def clone_repo_in_sandbox(
    sb: modal.Sandbox,
    git_clone: str,
    git_base_branch: str | None,
    git_feature_branch: str | None,
    workdir: str = "/workdir",
) -> bool:
    """
    Clone a git repository in the sandbox, optionally checkout a base branch,
    and optionally create a feature branch from it.

    Args:
        sb: The sandbox to clone into.
        git_clone: Repository to clone. Can be:
            - Full URL: https://github.com/owner/repo.git, git@github.com:owner/repo.git
            - Shorthand: owner/repo (uses gh CLI with your GitHub auth)
        git_base_branch: The base branch to checkout after cloning.
            If None, uses the repo's default branch (usually main/master).
        git_feature_branch: A new feature branch to create from the base branch.
            If None, stays on the base branch.
        workdir: The directory to clone into.

    Returns:
        True if successful, False otherwise.
    """
    try:
        repo, is_shorthand = _normalize_git_repo(git_clone)

        if is_shorthand:
            # Use gh repo clone for shorthand format (handles auth automatically)
            print(f"[INFO] Cloning {repo} to {workdir} using gh...")
            clone_cmd = ["gh", "repo", "clone", repo, workdir]
        else:
            # Use git clone for full URLs
            print(f"[INFO] Cloning {repo} to {workdir}...")
            clone_cmd = ["git", "clone", repo, workdir]

        p = sb.exec(*clone_cmd)
        p.wait()
        if p.returncode != 0:
            error = p.stderr.read()
            print(f"[ERROR] Failed to clone repository: {error}")
            return False

        # Checkout base branch if specified
        if git_base_branch:
            print(f"[INFO] Checking out base branch: {git_base_branch}")
            p = sb.exec("git", "checkout", git_base_branch, workdir=workdir)
            p.wait()
            if p.returncode != 0:
                error = p.stderr.read()
                print(f"[ERROR] Failed to checkout base branch: {error}")
                return False

        # Create feature branch if specified
        if git_feature_branch:
            print(f"[INFO] Creating feature branch: {git_feature_branch}")
            p = sb.exec("git", "checkout", "-b", git_feature_branch, workdir=workdir)
            p.wait()
            if p.returncode != 0:
                error = p.stderr.read()
                print(f"[ERROR] Failed to create feature branch: {error}")
                return False

        return True
    except Exception as e:
        print(f"[ERROR] Failed to clone repository: {e}")
        return False


def checkout_or_create_branch_in_sandbox(
    sb: modal.Sandbox,
    git_base_branch: str | None,
    git_feature_branch: str | None,
    workdir: str = "/workdir",
) -> bool:
    """
    Checkout a base branch and/or create a feature branch in an existing git repo.

    Args:
        sb: The sandbox with an existing git repo.
        git_base_branch: The base branch to checkout. If None, stays on current branch.
        git_feature_branch: A new feature branch to create. If None, stays on base branch.
        workdir: The working directory with the git repo.

    Returns:
        True if successful, False otherwise.
    """
    try:
        # Checkout base branch if specified
        if git_base_branch:
            # Check if the branch exists locally
            p = sb.exec(
                "git", "rev-parse", "--verify", git_base_branch, workdir=workdir
            )
            p.wait()
            branch_exists_locally = p.returncode == 0

            if branch_exists_locally:
                print(f"[INFO] Checking out existing local branch: {git_base_branch}")
                p = sb.exec("git", "checkout", git_base_branch, workdir=workdir)
            else:
                # Check if branch exists on remote
                p = sb.exec(
                    "git",
                    "ls-remote",
                    "--heads",
                    "origin",
                    git_base_branch,
                    workdir=workdir,
                )
                p.wait()
                branch_exists_remote = bool(p.stdout.read().strip())

                if branch_exists_remote:
                    print(f"[INFO] Checking out remote branch: {git_base_branch}")
                    p = sb.exec(
                        "git",
                        "checkout",
                        "-b",
                        git_base_branch,
                        "origin/" + git_base_branch,
                        workdir=workdir,
                    )
                else:
                    print(f"[ERROR] Base branch does not exist: {git_base_branch}")
                    return False

            p.wait()
            if p.returncode != 0:
                error = p.stderr.read()
                print(f"[ERROR] Failed to checkout base branch: {error}")
                return False

        # Create feature branch if specified
        if git_feature_branch:
            print(f"[INFO] Creating feature branch: {git_feature_branch}")
            p = sb.exec("git", "checkout", "-b", git_feature_branch, workdir=workdir)
            p.wait()
            if p.returncode != 0:
                error = p.stderr.read()
                print(f"[ERROR] Failed to create feature branch: {error}")
                return False

        return True
    except Exception as e:
        print(f"[ERROR] Failed to checkout/create branch: {e}")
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
    sandboxes = list(modal.Sandbox.list(app_id=_get_app().app_id))

    # Build a map of workdir volume names to volume info
    workdir_volumes: dict[str, dict] = {}
    for vol in modal.Volume.list():
        if vol.name and vol.name.startswith("workdir-"):
            workdir_volumes[vol.name] = {
                "name": vol.name,
                "id": vol.object_id,
            }

    results = []
    for sb in sandboxes:
        sandbox_info: dict = {
            "id": sb.object_id,
            "name": sb._name if "_name" in sb.__dict__ else None,
        }
        # Check for associated workdir volume
        expected_volume_name = f"workdir-{sb.object_id}"
        if expected_volume_name in workdir_volumes:
            sandbox_info["workdir_volume"] = workdir_volumes[expected_volume_name]
        else:
            sandbox_info["workdir_volume"] = None

        results.append(sandbox_info)

    return {"sandboxes": results}


def create(
    agent: Literal["codex", "claude_code", "gemini", "opencode", "cursor_agent"],
    modal_secret_names: list[str] | None = None,
    local_secret_keys: list[str] | None = None,
    timeout: int = 86400,
    idle_timeout: int = 86400,
    volumes: dict[str, modal.Volume] = dict(),
    copy_cwd: bool = False,
    setup_git: bool = True,
):
    """
    Create a sandbox for the specified agent.

    Args:
        agent: The agent type to create the sandbox for.
        modal_secret_names: Modal secret names to attach.
        local_secret_keys: Local environment keys to attach as secrets.
        timeout: The timeout for the sandbox in seconds.
        idle_timeout: The idle timeout for the sandbox in seconds.
        volumes: Volumes to mount to the sandbox.
        copy_cwd: Whether to copy the current directory to the sandbox (default: False).
        setup_git: Whether to setup git identity in the sandbox.

    NOTE: `git` setup reads from local git config (user.name, user.email)
    """
    workdir_volume_name = f"workdir-{uuid.uuid4()}"
    workdir_volume = modal.Volume.from_name(
        workdir_volume_name, create_if_missing=True, version=2
    )
    if copy_cwd:
        cwd = pathlib.Path.cwd()
        files_to_upload = filter_out_gitignore(cwd, include_git=True)

        def upload_file(batch, local_file: pathlib.Path, remote_path: str):
            batch.put_file(local_file, remote_path)

        with workdir_volume.batch_upload(force=True) as batch:
            with ThreadPoolExecutor(
                max_workers=max((os.cpu_count() or 1) * 2, 4)
            ) as executor:
                futures = [
                    executor.submit(
                        upload_file, batch, cwd / rel_path, rel_path.as_posix()
                    )
                    for rel_path in files_to_upload
                ]
                wait(futures)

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
            volumes={**volumes, "/workdir": workdir_volume},
            unencrypted_ports=[22],
            encrypted_ports=[3000, 4096, 5173, 8000, 8080, 8081],
            env={"IS_SANDBOX": "1", "HOME": "/root"},
        )

        with ThreadPoolExecutor(
            max_workers=max((os.cpu_count() or 1) * 2, 4)
        ) as executor:
            futures = []
            futures.append(executor.submit(copy_auth_files_to_sandbox, sb, agent))
            futures.append(
                executor.submit(
                    workdir_volume.rename,
                    old_name=workdir_volume_name,
                    new_name=f"workdir-{sb.object_id}",
                )
            )

            if setup_git:
                futures.append(executor.submit(setup_git_identity, sb))

            # Wait for git identity setup before git operations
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
