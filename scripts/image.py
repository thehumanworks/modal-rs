import os
import pathlib
import shlex
import subprocess
from functools import wraps
from typing import Final, Self

import modal

DEFAULT_APT_PACKAGES: Final[list[str]] = [
    # Version control & collaboration
    "git",
    # Networking & download
    "curl",
    "ca-certificates",
    "gnupg",
    "openssh-server",
    # C/C++ build toolchain (gcc, g++, make, libc-dev)
    "build-essential",
    # Utilities (keep small + commonly useful)
    "jq",
    "ripgrep",
]

DEFAULT_ENV: Final[dict[str, str]] = {
    "PATH": "/root/.local/bin:/usr/local/bin:/usr/local/sbin:/root/.cargo/bin:$PATH",
    "SHELL": "/bin/bash",
    "IS_SANDBOX": "1",
    "HOME": "/root",
}

# Note: Python 3.12 + uv come pre-installed via modal.Image.debian_slim()
DEFAULT_LANGUAGE_RUNTIMES: Final[list[str]] = ["nodejs", "rust"]

LANGUAGE_RUNTIME_COMMANDS: Final[dict[str, list[str]]] = {
    "rust": [
        "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal",
    ],
    "nodejs": [
        "mkdir -p /etc/apt/keyrings",
        "curl -fsSL https://deb.nodesource.com/gpgkey/nodesource-repo.gpg.key | gpg --dearmor -o /etc/apt/keyrings/nodesource.gpg",
        "echo 'deb [signed-by=/etc/apt/keyrings/nodesource.gpg] https://deb.nodesource.com/node_24.x nodistro main' | tee /etc/apt/sources.list.d/nodesource.list",
        "apt-get update && apt-get install -y --no-install-recommends nodejs && rm -rf /var/lib/apt/lists/*",
    ],
}

DEFAULT_WORKDIR: Final[str] = "/workdir"

IMAGE_CONFIG = modal.Dict.from_name("agi-config", create_if_missing=True)

app: modal.App | None = modal.App.lookup("agi", create_if_missing=True)


class ImageBuilder:
    image: modal.Image

    @staticmethod
    def from_id(image_id: str) -> "ImageBuilder":
        return ImageBuilder(image=modal.Image.from_id(image_id))

    @staticmethod
    def build_from_base(force_build=False) -> "ImageBuilder":
        info = IMAGE_CONFIG.get("base")
        if isinstance(info, dict) and not force_build:
            image_id = info.get("id")
            if isinstance(image_id, str) and image_id:
                print(f"Using cached base image {image_id}")
                return ImageBuilder.from_id(image_id)
        return ImageBuilder(build_base_image(force_build=force_build))

    def __init__(self, image: modal.Image | None = None, force_build=False):
        if image is not None and not force_build:
            self.image = image
        else:
            self.image = modal.Image.debian_slim(
                python_version="3.12", force_build=force_build
            )

    def with_apt_install(self, packages: list[str] | None = None) -> Self:
        if not packages:
            return self
        self.image = self.image.apt_install(*packages)
        return self

    def with_env(self, env: dict[str, str] | None = None) -> Self:
        if not env:
            return self
        self.image = self.image.env(env)
        return self

    def with_profile_path(self) -> Self:
        """Add PATH to .profile for interactive shell sessions."""
        self.image = self.image.run_commands(
            "echo 'export PATH=/root/.local/bin:/usr/local/bin:/usr/local/sbin:/root/.cargo/bin:$PATH' >> /root/.profile",
        )
        return self

    def with_ssh_prep(
        self, remote_url: str | None = None, local_path: str | None = None
    ) -> Self:
        """Prepare SSH directories and optionally bake authorized_keys into the image.

        Always creates /run/sshd. Optionally bakes /root/.ssh/authorized_keys from:
          - REMOTE_SSH_AUTHORIZED_KEYS_URL
          - LOCAL_SSH_AUTHORIZED_KEYS_PATH
        Remote URL takes precedence when both are set.
        """
        if remote_url is None:
            remote_url = os.getenv("REMOTE_SSH_AUTHORIZED_KEYS_URL")
        if local_path is None:
            local_path = os.getenv("LOCAL_SSH_AUTHORIZED_KEYS_PATH")

        self.image = self.image.run_commands(
            "mkdir -p /root/.ssh /run/sshd /etc/ssh/sshd_config.d",
            "echo 'AcceptEnv *' > /etc/ssh/sshd_config.d/accept-env.conf",
        )
        if remote_url is not None and len(remote_url.strip()) > 0:
            self.image = self.image.run_commands(
                f"curl -fsSL {shlex.quote(remote_url)} > /root/.ssh/authorized_keys"
            )
        elif (
            modal.is_local() and local_path is not None and len(local_path.strip()) > 0
        ):
            self.image = self.image.add_local_file(
                local_path=pathlib.Path(os.path.expanduser(local_path)).as_posix(),
                remote_path="/root/.ssh/authorized_keys",
                copy=True,
            )

        self.image = self.image.run_commands(
            "chmod 700 /root/.ssh",
            # authorized_keys may not exist if no keys were provided; don't fail the build.
            "test -f /root/.ssh/authorized_keys && chmod 600 /root/.ssh/authorized_keys || true",
        )
        return self

    def with_git_defaults(
        self,
        user_name: str | None = None,
        user_email: str | None = None,
        default_branch: str | None = None,
        pull_rebase: str | None = None,
    ) -> Self:
        """Bake global git defaults into the image.

        Defaults:
        - init.defaultBranch: "main" unless already set locally
        - pull.rebase: "false" (merge) unless already set locally
        """

        def _git_get(key: str) -> str | None:
            try:
                r = subprocess.run(
                    ["git", "config", "--global", "--get", key],
                    capture_output=True,
                    check=False,
                    text=True,
                )
            except FileNotFoundError:
                return None
            val = (r.stdout or "").strip()
            return val or None

        user_name = user_name or _git_get("user.name")
        user_email = user_email or _git_get("user.email")
        default_branch = default_branch or _git_get("init.defaultBranch") or "main"
        pull_rebase = pull_rebase or _git_get("pull.rebase") or "false"

        cmds: list[str] = [
            f"git config --global init.defaultBranch {shlex.quote(default_branch)}",
            f"git config --global pull.rebase {shlex.quote(pull_rebase)}",
        ]
        if user_name:
            cmds.append(f"git config --global user.name {shlex.quote(user_name)}")
        if user_email:
            cmds.append(f"git config --global user.email {shlex.quote(user_email)}")

        self.image = self.image.run_commands(*cmds)
        return self

    def with_language_runtimes(self, languages: list[str] | None = None) -> Self:
        if not languages:
            return self
        for language in languages:
            if language not in LANGUAGE_RUNTIME_COMMANDS:
                continue
            for command in LANGUAGE_RUNTIME_COMMANDS[language]:
                self.image = self.image.run_commands(command)
        return self

    def with_codex(self, force_build=False) -> Self:
        """Install OpenAI Codex CLI. Requires nodejs to be installed first."""
        self.image = self.image.env({"CODEX_HOME": "/root/.codex"}).run_commands(
            "npm install -g @openai/codex@alpha",
            "mkdir -p /root/.codex",
            force_build=force_build,
        )
        return self

    def with_claude(self, force_build=False) -> Self:
        """Install Claude Code CLI. Requires nodejs to be installed first."""
        self.image = self.image.run_commands(
            "npm install -g @anthropic-ai/claude-code@latest",
            "mkdir -p /root/.claude",
            force_build=force_build,
        )
        return self

    def with_workdir(self, workdir: str | None = None) -> Self:
        if not workdir:
            return self
        self.image = self.image.workdir(workdir)
        return self

    def build(
        self,
        modal_app: modal.App | None = None,
        entrypoint: list[str] | str | None = None,
    ) -> modal.Image:
        if entrypoint:
            if isinstance(entrypoint, str):
                entrypoint_args = shlex.split(entrypoint)
            elif isinstance(entrypoint, list) and all(
                isinstance(x, str) for x in entrypoint
            ):
                entrypoint_args = entrypoint
            else:
                raise ValueError("entrypoint must be a string or list of strings")
            self.image = self.image.entrypoint(entrypoint_args)
        return self.image.build(modal_app or _get_app())


def build_base_image(
    force_build: bool = False,
) -> modal.Image:
    with modal.enable_output():
        image = (
            ImageBuilder(force_build=force_build)
            .with_apt_install(packages=DEFAULT_APT_PACKAGES)
            .with_env(env=DEFAULT_ENV)
            .with_profile_path()
            .with_ssh_prep()
            .with_git_defaults()
            .with_language_runtimes(languages=DEFAULT_LANGUAGE_RUNTIMES)
            .with_workdir(workdir=DEFAULT_WORKDIR)
            .build(modal_app=app)
        )

        IMAGE_CONFIG.update({"base": {"id": image.object_id}})
        return image


def build_codex_image(force_build: bool = False) -> modal.Image:
    with modal.enable_output():
        image = (
            ImageBuilder.build_from_base(force_build=False)
            .with_codex(force_build=force_build)
            .build(modal_app=app)
        )

    IMAGE_CONFIG.update({"codex": {"id": image.object_id}})
    return image


def build_claude_image(force_build: bool = False) -> modal.Image:
    with modal.enable_output():
        image = (
            ImageBuilder.build_from_base(force_build=False)
            .with_claude(force_build=force_build)
            .build(modal_app=app)
        )

    IMAGE_CONFIG.update({"claude": {"id": image.object_id}})
    return image


def get_base_image(use_latest: bool = True):
    if use_latest:
        info = IMAGE_CONFIG.get("base")
        if info:
            return modal.Image.from_id(info["id"])
    return build_base_image()


def get_codex_image(use_latest: bool = True):
    if use_latest:
        info = IMAGE_CONFIG.get("codex")
        if info:
            return modal.Image.from_id(info["id"])
    return build_codex_image()


def get_claude_image(use_latest: bool = True):
    if use_latest:
        info = IMAGE_CONFIG.get("claude")
        if info:
            return modal.Image.from_id(info["id"])
    return build_claude_image()


def rebuild_images(
    base: bool = True, codex: bool = True, claude: bool = True
) -> dict[str, str | bool]:
    if not base and not codex and not claude:
        raise ValueError(
            "at least one target image must be selected: base, codex, and/or claude"
        )

    result: dict[str, str | bool] = {
        "base_requested": base,
        "codex_requested": codex,
        "claude_requested": claude,
    }
    if base:
        result["base_image_id"] = build_base_image(force_build=True).object_id
    if codex:
        result["codex_image_id"] = build_codex_image(force_build=True).object_id
    if claude:
        result["claude_image_id"] = build_claude_image(force_build=True).object_id
    return result


def _image_id(fn):
    @wraps(fn)
    def wrapper(*args, **kwargs):
        return {"image_id": fn(*args, **kwargs).object_id}

    return wrapper
