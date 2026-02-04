from __future__ import annotations

import concurrent.futures
import json
import os
import shlex
import shutil
import subprocess
import sys
import sysconfig
import threading
import time
from dataclasses import dataclass
from pathlib import Path, PurePosixPath
from typing import Iterable

import modal
import pathspec
import typer

from . import image as img

CLI = typer.Typer(no_args_is_help=True, rich_markup_mode="rich")
CODEX = typer.Typer(no_args_is_help=True, help="Manage Codex sandboxes")
CLI.add_typer(CODEX, name="codex")

DEFAULT_WORKDIR = "/workdir"
DEFAULT_TIMEOUT_SECS = 86_400
DEFAULT_IDLE_TIMEOUT_SECS = 86_400
DEFAULT_ENCRYPTED_PORTS = [3000, 4096, 5173, 8000, 8080, 8081]
DEFAULT_UNENCRYPTED_PORTS = [22]
DEFAULT_TRANSFER_CHUNK_SIZE = 1024 * 1024
DEFAULT_MAX_WORKERS = max(32, (os.cpu_count() or 4))
REGISTRY_PATH = Path.home() / ".modalpy" / "sandboxes.json"
_REGISTRY_LOCK = threading.Lock()


@dataclass(frozen=True)
class SandboxAlias:
    name: str
    sandbox_id: str


def _modal_app() -> modal.App:
    return modal.App.lookup("agi", create_if_missing=True)


def _codex_image() -> modal.Image:
    return img.get_codex_image()


def _gil_enabled_status() -> tuple[bool | None, str]:
    if hasattr(sys, "_is_gil_enabled"):
        try:
            return bool(sys._is_gil_enabled()), "sys._is_gil_enabled"  # type: ignore[attr-defined]
        except Exception:
            return None, "sys._is_gil_enabled"
    cfg = sysconfig.get_config_var("Py_GIL_DISABLED")
    if cfg is None:
        return None, "sysconfig"
    return cfg == 0, "sysconfig"


def _warn_if_gil_active() -> None:
    gil_enabled, source = _gil_enabled_status()
    if gil_enabled is None:
        typer.secho(
            "Unable to verify GIL status. Use a free-threaded Python (3.14t) and set PYTHON_GIL=0.",
            err=True,
            fg=typer.colors.YELLOW,
        )
        return
    if gil_enabled:
        typer.secho(
            f"GIL appears enabled (source={source}). For max throughput, run with PYTHON_GIL=0 on 3.14t.",
            err=True,
            fg=typer.colors.YELLOW,
        )


def _load_registry() -> dict:
    if not REGISTRY_PATH.exists():
        return {"version": 1, "sandboxes": {}}
    try:
        with REGISTRY_PATH.open("r", encoding="utf-8") as f:
            data = json.load(f)
        if not isinstance(data, dict) or "sandboxes" not in data:
            return {"version": 1, "sandboxes": {}}
        return data
    except Exception:
        return {"version": 1, "sandboxes": {}}


def _save_registry(data: dict) -> None:
    REGISTRY_PATH.parent.mkdir(parents=True, exist_ok=True)
    with REGISTRY_PATH.open("w", encoding="utf-8") as f:
        json.dump(data, f, indent=2, sort_keys=True)


def _register_alias(alias: SandboxAlias) -> None:
    with _REGISTRY_LOCK:
        data = _load_registry()
        data.setdefault("sandboxes", {})[alias.name] = {
            "id": alias.sandbox_id,
            "app": _modal_app().name,
            "created_at": time.time(),
        }
        _save_registry(data)


def _unregister_alias(alias_or_id: str) -> None:
    with _REGISTRY_LOCK:
        data = _load_registry()
        sandboxes = data.get("sandboxes", {})
        to_delete = [name for name, entry in sandboxes.items() if name == alias_or_id or entry.get("id") == alias_or_id]
        for name in to_delete:
            sandboxes.pop(name, None)
        data["sandboxes"] = sandboxes
        _save_registry(data)


def _resolve_alias(name: str) -> str | None:
    data = _load_registry()
    entry = data.get("sandboxes", {}).get(name)
    if entry:
        return entry.get("id")
    return None


def _format_alias(prefix: str, sandbox_id: str) -> str:
    return f"{prefix}-{sandbox_id}"


def _resolve_sandbox(sandbox_id: str | None, sandbox_name: str | None) -> modal.Sandbox:
    if bool(sandbox_id) == bool(sandbox_name):
        raise typer.BadParameter("Provide exactly one of --sandbox-id or --sandbox-name")
    if sandbox_id:
        return modal.Sandbox.from_id(sandbox_id)
    alias_id = _resolve_alias(sandbox_name or "")
    if alias_id:
        return modal.Sandbox.from_id(alias_id)
    try:
        return modal.Sandbox.from_name(_modal_app().name, sandbox_name or "")
    except Exception as exc:
        raise typer.BadParameter(f"Sandbox not found: {sandbox_name}") from exc


def _normalize_remote_path(path: str | None, workdir: str = DEFAULT_WORKDIR) -> str:
    if not path:
        return workdir
    posix = PurePosixPath(path)
    if not posix.is_absolute():
        posix = PurePosixPath(workdir) / posix
    return "/" + str(posix).lstrip("/")


def _git_available(root: Path) -> bool:
    return (root / ".git").exists() and shutil.which("git") is not None


def _git_ls_files(root: Path) -> list[Path] | None:
    result = subprocess.run(
        ["git", "-C", str(root), "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
        check=False,
        capture_output=True,
    )
    if result.returncode != 0:
        return None
    files = []
    for raw in result.stdout.split(b"\x00"):
        if not raw:
            continue
        files.append(root / raw.decode("utf-8"))
    return files


def _build_gitignore_spec(root: Path) -> pathspec.PathSpec | None:
    patterns: list[str] = []
    for dirpath, dirnames, filenames in os.walk(root):
        if ".git" in dirnames:
            dirnames.remove(".git")
        if ".gitignore" not in filenames:
            continue
        gitignore_path = Path(dirpath) / ".gitignore"
        rel_dir = Path(dirpath).relative_to(root)
        prefix = "" if rel_dir == Path(".") else f"{rel_dir.as_posix()}/"
        try:
            lines = gitignore_path.read_text(encoding="utf-8").splitlines()
        except OSError:
            continue
        for line in lines:
            stripped = line.strip()
            if not stripped or stripped.startswith("#"):
                continue
            negated = stripped.startswith("!")
            pattern = stripped[1:] if negated else stripped
            combined = f"{prefix}{pattern}" if prefix else pattern
            if negated:
                combined = f"!{combined}"
            patterns.append(combined)
    if not patterns:
        return None
    return pathspec.PathSpec.from_lines("gitignore", patterns)


def _collect_local_files(
    root: Path,
    *,
    include_git: bool = True,
    respect_gitignore: bool = True,
    use_git: bool | None = None,
) -> list[Path]:
    if use_git is None:
        use_git = respect_gitignore and _git_available(root)

    files: list[Path] = []
    if use_git:
        git_files = _git_ls_files(root)
        if git_files is None:
            use_git = False
        else:
            files.extend(git_files)

    if not use_git:
        spec = _build_gitignore_spec(root) if respect_gitignore else None
        for path in root.rglob("*"):
            if not path.is_file():
                continue
            rel = path.relative_to(root)
            if rel.parts and rel.parts[0] == ".git" and not include_git:
                continue
            if spec and spec.match_file(rel.as_posix()):
                continue
            files.append(path)

    if include_git and (root / ".git").exists():
        for path in (root / ".git").rglob("*"):
            if path.is_file():
                files.append(path)

    unique = sorted(set(files))
    return unique


def _copy_stream(src, dst) -> None:
    while True:
        chunk = src.read(DEFAULT_TRANSFER_CHUNK_SIZE)
        if not chunk:
            break
        dst.write(chunk)


def _upload_file(sandbox: modal.Sandbox, local_path: Path, remote_path: str) -> None:
    remote_parent = str(PurePosixPath(remote_path).parent)
    sandbox.mkdir(remote_parent, parents=True)
    with sandbox.open(remote_path, "wb") as remote_f:
        with local_path.open("rb") as local_f:
            _copy_stream(local_f, remote_f)
        remote_f.flush()


def _download_file(sandbox: modal.Sandbox, remote_path: str, local_path: Path) -> None:
    local_path.parent.mkdir(parents=True, exist_ok=True)
    with sandbox.open(remote_path, "rb") as remote_f:
        with local_path.open("wb") as local_f:
            _copy_stream(remote_f, local_f)
        local_f.flush()


def _upload_directory(
    sandbox: modal.Sandbox,
    local_root: Path,
    remote_root: str,
    *,
    include_git: bool = True,
    respect_gitignore: bool = True,
    max_workers: int = DEFAULT_MAX_WORKERS,
) -> None:
    files = _collect_local_files(local_root, include_git=include_git, respect_gitignore=respect_gitignore)
    if not files:
        return
    remote_root_posix = PurePosixPath(remote_root)
    with concurrent.futures.ThreadPoolExecutor(max_workers=max_workers) as executor:
        futures = []
        for path in files:
            rel = path.relative_to(local_root)
            remote_path = str(remote_root_posix / rel.as_posix())
            futures.append(executor.submit(_upload_file, sandbox, path, remote_path))
        _await_futures(futures)


def _await_futures(futures: Iterable[concurrent.futures.Future]) -> None:
    for future in concurrent.futures.as_completed(futures):
        future.result()


def _run_exec(sandbox: modal.Sandbox, *args: str, text: bool = True) -> modal.container_process.ContainerProcess:
    return sandbox.exec(*args, text=text)


def _setup_codex_auth(sandbox: modal.Sandbox) -> None:
    auth_path = Path.home() / ".codex" / "auth.json"
    if not auth_path.exists():
        return
    sandbox.mkdir("/root/.codex", parents=True)
    _upload_file(sandbox, auth_path, "/root/.codex/auth.json")


def _setup_git(sandbox: modal.Sandbox) -> None:
    proc = _run_exec(sandbox, "gh", "auth", "setup-git", text=True)
    for line in proc.stdout:
        typer.echo(line.rstrip("\n"))
    proc.wait()

    name = _get_git_config("user.name")
    email = _get_git_config("user.email")
    if name:
        _run_exec(sandbox, "git", "config", "--global", "user.name", name).wait()
    if email:
        _run_exec(sandbox, "git", "config", "--global", "user.email", email).wait()


def _get_git_config(key: str) -> str | None:
    result = subprocess.run(["git", "config", "--global", key], check=False, capture_output=True, text=True)
    value = result.stdout.strip()
    return value or None


def _sandbox_is_dir(sandbox: modal.Sandbox, remote_path: str) -> bool:
    cmd = f"test -d {shlex.quote(remote_path)}"
    proc = _run_exec(sandbox, "bash", "-lc", cmd, text=True)
    proc.wait()
    return proc.returncode == 0


def _sandbox_path_exists(sandbox: modal.Sandbox, remote_path: str) -> bool:
    cmd = f"test -e {shlex.quote(remote_path)}"
    proc = _run_exec(sandbox, "bash", "-lc", cmd, text=True)
    proc.wait()
    return proc.returncode == 0


def _list_remote_files(sandbox: modal.Sandbox, remote_dir: str) -> list[str]:
    cmd = f"cd {shlex.quote(remote_dir)} && find . -type f -print0"
    proc = _run_exec(sandbox, "bash", "-lc", cmd, text=False)
    data = proc.stdout.read()
    proc.wait()
    if proc.returncode != 0:
        stderr = proc.stderr.read().decode("utf-8", errors="replace") if proc.stderr else ""
        raise RuntimeError(f"Failed to list remote files: {stderr}")
    files = []
    for raw in data.split(b"\x00"):
        if not raw:
            continue
        rel = raw.decode("utf-8").lstrip("./")
        files.append(rel)
    return files


def _download_directory(
    sandbox: modal.Sandbox,
    remote_dir: str,
    local_root: Path,
    *,
    max_workers: int = DEFAULT_MAX_WORKERS,
) -> None:
    files = _list_remote_files(sandbox, remote_dir)
    if not files:
        return
    remote_root_posix = PurePosixPath(remote_dir)
    with concurrent.futures.ThreadPoolExecutor(max_workers=max_workers) as executor:
        futures = []
        for rel in files:
            remote_path = str(remote_root_posix / rel)
            local_path = local_root / rel
            futures.append(executor.submit(_download_file, sandbox, remote_path, local_path))
        _await_futures(futures)


def _build_codex_command(prompt: str, model: str, reasoning_effort: str, resume: str | None) -> list[str]:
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


def _create_codex_sandbox(
    *,
    name_prefix: str | None,
    copy_cwd: bool,
    workdir: str,
    max_workers: int,
) -> SandboxAlias:
    with modal.enable_output():
        sandbox = modal.Sandbox.create(
            app=_modal_app(),
            image=_codex_image(),
            secrets=[
                modal.Secret.from_local_environ(["GITHUB_TOKEN"]),
                modal.Secret.from_dotenv(),
            ],
            workdir=workdir,
            timeout=DEFAULT_TIMEOUT_SECS,
            idle_timeout=DEFAULT_IDLE_TIMEOUT_SECS,
            encrypted_ports=DEFAULT_ENCRYPTED_PORTS,
            unencrypted_ports=DEFAULT_UNENCRYPTED_PORTS,
            name=name_prefix or None,
        )

    alias = SandboxAlias(
        name=_format_alias(name_prefix, sandbox.object_id) if name_prefix else sandbox.object_id,
        sandbox_id=sandbox.object_id,
    )

    with concurrent.futures.ThreadPoolExecutor(max_workers=min(8, max_workers)) as executor:
        futures = [
            executor.submit(_setup_codex_auth, sandbox),
            executor.submit(_setup_git, sandbox),
        ]
        if copy_cwd:
            futures.append(
                executor.submit(
                    _upload_directory,
                    sandbox,
                    Path.cwd(),
                    workdir,
                    include_git=True,
                    respect_gitignore=True,
                    max_workers=max_workers,
                )
            )
        _await_futures(futures)

    if name_prefix:
        _register_alias(alias)
    return alias


def _ensure_ssh_access(sandbox: modal.Sandbox, pubkeys: list[str]) -> None:
    if not pubkeys:
        return
    sandbox.mkdir("/root/.ssh", parents=True)
    _run_exec(
        sandbox,
        "bash",
        "-lc",
        "chmod 700 /root/.ssh && touch /root/.ssh/authorized_keys",
        text=True,
    ).wait()
    with sandbox.open("/root/.ssh/authorized_keys", "a") as f:
        for key in pubkeys:
            f.write(key.strip() + "\n")
        f.flush()
    _run_exec(
        sandbox,
        "bash",
        "-lc",
        "mkdir -p /run/sshd && (pgrep sshd >/dev/null || /usr/sbin/sshd)",
        text=True,
    ).wait()


def _load_pubkeys(paths: list[str]) -> list[str]:
    import requests

    keys: list[str] = []
    for path in paths:
        expanded = os.path.expanduser(path)
        if expanded.startswith("http://") or expanded.startswith("https://"):
            resp = requests.get(expanded, timeout=10)
            resp.raise_for_status()
            keys.append(resp.text)
        else:
            p = Path(expanded)
            if not p.exists():
                typer.secho(f"SSH pubkey not found: {expanded}", err=True, fg=typer.colors.YELLOW)
                continue
            keys.append(p.read_text(encoding="utf-8"))
    return keys


@CLI.callback()
def main() -> None:
    """AGI: manage Modal sandboxes with Codex preinstalled."""
    _warn_if_gil_active()


@CODEX.command("up")
def codex_up(
    n: int = typer.Option(1, "-n", "--n", help="Number of sandboxes to create"),
    name: str | None = typer.Option(None, "--name", help="Name prefix for the sandbox"),
    copy_cwd: bool = typer.Option(True, "--copy/--no-copy", help="Copy current directory to sandbox"),
    workdir: str = typer.Option(DEFAULT_WORKDIR, "--workdir", help="Remote workdir in sandbox"),
    max_workers: int = typer.Option(DEFAULT_MAX_WORKERS, "--max-workers", help="Max worker threads"),
) -> None:
    """Create one or more Codex sandboxes."""
    if n < 1:
        raise typer.BadParameter("-n must be >= 1")

    def _create_one(index: int) -> SandboxAlias:
        prefix = None
        if name:
            prefix = name if n == 1 else f"{name}-{index + 1}"
        return _create_codex_sandbox(
            name_prefix=prefix,
            copy_cwd=copy_cwd,
            workdir=workdir,
            max_workers=max_workers,
        )

    with concurrent.futures.ThreadPoolExecutor(max_workers=min(n, max_workers)) as executor:
        futures = [executor.submit(_create_one, idx) for idx in range(n)]
        aliases = [future.result() for future in futures]

    for alias in aliases:
        typer.echo(json.dumps({"sandbox_id": alias.sandbox_id, "sandbox_name": alias.name}))


@CODEX.command("exec")
def codex_exec(
    prompt: str = typer.Option(..., "--prompt", "-p", help="Prompt to send to Codex"),
    sandbox_id: str | None = typer.Option(None, "--sandbox-id", help="Sandbox ID"),
    sandbox_name: str | None = typer.Option(None, "--sandbox-name", help="Sandbox name or alias"),
    model: str = typer.Option("gpt-5.2", "--model", help="Model name"),
    reasoning_effort: str = typer.Option("low", "--reasoning-effort", help="Reasoning effort"),
    resume: str | None = typer.Option("last", "--resume", help="Resume session ID or 'last'"),
    no_resume: bool = typer.Option(False, "--no-resume", help="Start a new session"),
) -> None:
    """Execute Codex inside a sandbox."""
    sandbox = _resolve_sandbox(sandbox_id, sandbox_name)
    resume_value = None if no_resume else resume
    cmd = _build_codex_command(prompt, model, reasoning_effort, resume_value)
    with modal.enable_output():
        proc = _run_exec(sandbox, *cmd, text=True)
        for line in proc.stdout:
            typer.echo(line.rstrip("\n"))
        proc.wait()
        if proc.returncode != 0:
            if proc.stderr:
                typer.echo(proc.stderr.read(), err=True)
            raise typer.Exit(code=proc.returncode or 1)


@CODEX.command("down")
def codex_down(
    sandbox_id: str | None = typer.Argument(None),
    sandbox_name: str | None = typer.Option(None, "--sandbox-name", help="Sandbox name or alias"),
    all_sandboxes: bool = typer.Option(False, "--all", help="Terminate all running sandboxes"),
) -> None:
    """Terminate a sandbox (or all sandboxes)."""
    if all_sandboxes:
        app_id = _modal_app().app_id
        for sb in modal.Sandbox.list(app_id=app_id):
            sb.terminate()
            _unregister_alias(sb.object_id)
            typer.echo(json.dumps({"sandbox_id": sb.object_id, "status": "terminated"}))
        return

    sandbox = _resolve_sandbox(sandbox_id, sandbox_name)
    sandbox.terminate()
    _unregister_alias(sandbox.object_id)
    typer.echo(json.dumps({"sandbox_id": sandbox.object_id, "status": "terminated"}))


@CODEX.command("pull")
def codex_pull(
    sandbox_id: str | None = typer.Argument(None),
    sandbox_name: str | None = typer.Option(None, "--sandbox-name", help="Sandbox name or alias"),
    path: str | None = typer.Option(None, "--path", help="Remote path (default /workdir)"),
    dest: Path = typer.Option(Path.cwd(), "--dest", help="Local destination"),
    max_workers: int = typer.Option(DEFAULT_MAX_WORKERS, "--max-workers", help="Max worker threads"),
    all_sandboxes: bool = typer.Option(False, "--all", help="Pull from all running sandboxes"),
) -> None:
    """Pull files/directories from a sandbox."""
    remote_path = _normalize_remote_path(path)

    def _pull_one(sb: modal.Sandbox, label: str, dest_root: Path) -> None:
        if not _sandbox_path_exists(sb, remote_path):
            raise typer.BadParameter(f"Remote path does not exist: {remote_path}")
        if _sandbox_is_dir(sb, remote_path):
            _download_directory(sb, remote_path, dest_root, max_workers=max_workers)
        else:
            filename = Path(remote_path).name
            target = dest_root / filename if dest_root.is_dir() else dest_root
            _download_file(sb, remote_path, target)
        typer.echo(json.dumps({"sandbox": label, "path": remote_path, "dest": str(dest_root)}))

    if all_sandboxes:
        app_id = _modal_app().app_id
        with concurrent.futures.ThreadPoolExecutor(max_workers=max_workers) as executor:
            futures = []
            for sb in modal.Sandbox.list(app_id=app_id):
                sandbox_dest = dest / sb.object_id
                futures.append(executor.submit(_pull_one, sb, sb.object_id, sandbox_dest))
            _await_futures(futures)
        return

    sandbox = _resolve_sandbox(sandbox_id, sandbox_name)
    _pull_one(sandbox, sandbox.object_id, dest)


@CODEX.command("cp")
def codex_cp(
    sandbox_id: str | None = typer.Argument(None),
    sandbox_name: str | None = typer.Option(None, "--sandbox-name", help="Sandbox name or alias"),
    local_path: Path = typer.Option(..., "--local-path", exists=True, help="Local file or directory"),
    remote_path: str | None = typer.Option(None, "--remote-path", help="Remote path (default /workdir)"),
    recursive: bool = typer.Option(True, "--recursive/--no-recursion", help="Copy directories recursively"),
    max_workers: int = typer.Option(DEFAULT_MAX_WORKERS, "--max-workers", help="Max worker threads"),
) -> None:
    """Copy a local file or directory to a sandbox."""
    sandbox = _resolve_sandbox(sandbox_id, sandbox_name)
    remote_root = _normalize_remote_path(remote_path)
    if local_path.is_dir():
        if not recursive:
            raise typer.BadParameter("--no-recursion used with a directory")
        if remote_path is None or remote_path.endswith("/"):
            remote_root = str(PurePosixPath(remote_root) / local_path.name)
        _upload_directory(
            sandbox,
            local_path,
            remote_root,
            include_git=True,
            respect_gitignore=False,
            max_workers=max_workers,
        )
    else:
        if remote_path is None or remote_path.endswith("/"):
            remote_root = str(PurePosixPath(remote_root) / local_path.name)
        _upload_file(sandbox, local_path, remote_root)
    typer.echo(json.dumps({"sandbox_id": sandbox.object_id, "local": str(local_path), "remote": remote_root}))


@CODEX.command("tunnel")
def codex_tunnel(
    sandbox_id: str | None = typer.Argument(None),
    sandbox_name: str | None = typer.Option(None, "--sandbox-name", help="Sandbox name or alias"),
    pubkey_paths: list[str] = typer.Option(
        [str(Path.home() / ".ssh" / "id_ed25519.pub")],
        "--pubkey-path",
        help="SSH public key path or URL (repeatable)",
    ),
) -> None:
    """Print SSH tunnel info for a sandbox."""
    sandbox = _resolve_sandbox(sandbox_id, sandbox_name)
    pubkeys = _load_pubkeys(pubkey_paths)
    if not pubkeys:
        typer.secho("No SSH public keys loaded; tunnel will likely be inaccessible.", err=True, fg=typer.colors.YELLOW)
    _ensure_ssh_access(sandbox, pubkeys)

    tunnels = sandbox.tunnels()
    ssh_tunnel = tunnels.get(22)
    if not ssh_tunnel:
        raise typer.Exit(code=1)

    host = ssh_tunnel.unencrypted_host
    port = ssh_tunnel.unencrypted_port
    typer.echo(json.dumps({"host": host, "port": port, "user": "root"}))
    typer.echo(f"ssh -p {port} root@{host}")


if __name__ == "__main__":
    CLI()
