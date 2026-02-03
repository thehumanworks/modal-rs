import os
import shlex
from functools import wraps
from typing import Final, Self
import requests
import modal

from . import config

DEFAULT_APT_PACKAGES: Final[list[str]] = [
    # Version control & collaboration
    "git",
    "gh",
    # Networking & download
    "curl",
    "wget",
    "ca-certificates",
    "gnupg",
    "openssh-server",
    # C/C++ build toolchain (gcc, g++, make, libc-dev)
    "build-essential",
    # Utilities
    "jq",
    "yq",
    "ripgrep",
    "tree",
    "zip",
    "unzip",
    "less",
]

DEFAULT_ENV: Final[dict[str, str]] = {
    "PATH": "/root/.local/bin:/usr/local/bin:/usr/local/sbin:/usr/local/go/bin:/root/.cargo/bin:$PATH",
    "IS_SANDBOX": "1",
    "HOME": "/root",
}

# Note: Python 3.12 + uv come pre-installed via modal.Image.debian_slim()
DEFAULT_LANGUAGE_RUNTIMES: Final[list[str]] = ["nodejs", "rust", "go"]

LANGUAGE_RUNTIME_COMMANDS: Final[dict[str, list[str]]] = {
    "rust": [
        "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y",
    ],
    "go": [
        "curl -fsSL https://go.dev/dl/go1.25.6.linux-amd64.tar.gz | tar -xz -C /usr/local",
    ],
    "nodejs": [
        "mkdir -p /etc/apt/keyrings",
        "curl -fsSL https://deb.nodesource.com/gpgkey/nodesource-repo.gpg.key | gpg --dearmor -o /etc/apt/keyrings/nodesource.gpg",
        "echo 'deb [signed-by=/etc/apt/keyrings/nodesource.gpg] https://deb.nodesource.com/node_24.x nodistro main' | tee /etc/apt/sources.list.d/nodesource.list",
        "apt-get update && apt-get install -y nodejs",
    ],
}

DEFAULT_SSH_PUBKEY_PATHS: Final[list[str]] = [
    os.path.expanduser("~/.ssh/id_ed25519.pub"),
    "https://sshid.io/thehuman",
]

DEFAULT_WORKDIR: Final[str] = "/workdir"

app = modal.App.lookup("image-builder", create_if_missing=True)


class ImageBuilder:
    image: modal.Image

    @staticmethod
    def from_id(image_id: str) -> "ImageBuilder":
        return ImageBuilder(image=modal.Image.from_id(image_id=image_id))

    @staticmethod
    def build_from_base() -> "ImageBuilder":
        base_image_id = config.get_base_image_id()
        if not base_image_id:
            raise ValueError("Base image ID not found")
        return ImageBuilder.from_id(base_image_id)

    def __init__(self, image: modal.Image | None = None):
        if image:
            self.image = image
        else:
            self.image = modal.Image.debian_slim(python_version="3.12")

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
            "echo 'export PATH=/root/.local/bin:/usr/local/bin:/usr/local/sbin:/usr/local/go/bin:/root/.cargo/bin:$PATH' >> /root/.profile",
        )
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

    def with_codex(self) -> Self:
        """Install OpenAI Codex CLI. Requires nodejs to be installed first."""
        self.image = self.image.env({"CODEX_HOME": "/root/.codex"}).run_commands(
            "npm install -g @openai/codex@alpha",
            "mkdir -p /root/.codex",
        )
        return self

    def with_opencode(self) -> Self:
        """Install Opencode CLI."""
        self.image = self.image.env({"PATH": "/root/.opencode/bin:$PATH"}).run_commands(
            "bash -lc 'set -euxo pipefail; curl -fsSL https://opencode.ai/install | bash'",
            "mkdir -p /root/.opencode",
            "ln -s /root/.opencode/bin/opencode /usr/local/bin/opencode",
            "chmod +x /usr/local/bin/opencode",
        )
        return self

    def with_claude_code(self):
        self.image = self.image.env({"IS_SANDBOX": "1"}).run_commands(
            "npm install -g @anthropic-ai/claude-code@latest", "mkdir -p /root/.claude"
        )
        return self

    def with_gemini(self):
        self.image = self.image.env({"IS_SANDBOX": "1"}).run_commands(
            "npm install -g @google/gemini-cli@nightly", "mkdir -p /root/.gemini"
        )
        return self

    def with_workdir(self, workdir: str | None = None) -> Self:
        if not workdir:
            return self
        self.image = self.image.workdir(workdir)
        return self

    def with_ssh(self, ssh_pubkeys: list[str] | None = None) -> Self:
        if not ssh_pubkeys:
            return self
        self.image = self.image.run_commands(
            "mkdir -p /run/sshd /root/.ssh",
            "chmod 700 /root/.ssh",
        )
        for ssh_pubkey in ssh_pubkeys:
            command = f"printf '%s\\n' {shlex.quote(ssh_pubkey)} >> /root/.ssh/authorized_keys"
            self.image = self.image.run_commands(command)
        self.image = self.image.run_commands("chmod 600 /root/.ssh/authorized_keys")
        return self

    def build(
        self,
        modal_app: modal.App | None = None,
        entrypoint: list[str] | str | None = None,
    ) -> modal.Image:
        if entrypoint:
            if isinstance(entrypoint, str):
                entrypoint_args = shlex.split(entrypoint)
            elif isinstance(entrypoint, list) and all(isinstance(x, str) for x in entrypoint):
                entrypoint_args = entrypoint
            else:
                raise ValueError("entrypoint must be a string or list of strings")
            self.image = self.image.entrypoint(entrypoint_args)
        return self.image.build(modal_app or app)


def build_base_image(
    apt_packages: list[str] | None = None,
    env: dict[str, str] | None = None,
    languages: list[str] | None = None,
    workdir: str | None = None,
) -> modal.Image:
    """Build base image with apt packages, language runtimes, without SSH.

    All parameters default to module-level DEFAULT_* constants if not specified.
    """
    with modal.enable_output():
        image = (
            ImageBuilder()
            .with_apt_install(packages=apt_packages or DEFAULT_APT_PACKAGES)
            .with_env(env=env or DEFAULT_ENV)
            .with_profile_path()
            .with_language_runtimes(languages=languages or DEFAULT_LANGUAGE_RUNTIMES)
            .with_workdir(workdir=workdir or DEFAULT_WORKDIR)
            .build(modal_app=app)
        )
        config.set_image_id("base", image.object_id)
        return image


def build_base_image_with_ssh(
    ssh_pubkey_paths: list[str],
) -> modal.Image:
    with modal.enable_output():
        ssh_pubkeys = []
        for p in ssh_pubkey_paths:
            if p.startswith("https"):
                response = requests.get(p, timeout=10)
                response.raise_for_status()
                ssh_pubkeys.append(response.text)
            elif os.path.exists(p):
                with open(p, "r") as f:
                    ssh_pubkeys.append(f.read())
            else:
                raise ValueError(f"Invalid SSH pubkey path: {p}")

        if not ssh_pubkeys or len(ssh_pubkeys) == 0:
            raise ValueError("No SSH pubkeys found")

        image = (
            ImageBuilder.build_from_base()
            .with_ssh(ssh_pubkeys=ssh_pubkeys)
            .build(modal_app=app)
        )
    config.set_image_id("base_with_ssh", image.object_id)
    return image


def build_codex_image() -> modal.Image:
    with modal.enable_output():
        image = ImageBuilder.build_from_base().with_codex().build(modal_app=app)
    config.set_image_id("codex", image.object_id)
    return image


def build_claude_code_image() -> modal.Image:
    with modal.enable_output():
        image = ImageBuilder.build_from_base().with_claude_code().build(modal_app=app)
    config.set_image_id("claude_code", image.object_id)
    return image


def build_gemini_image() -> modal.Image:
    with modal.enable_output():
        image = ImageBuilder.build_from_base().with_gemini().build(modal_app=app)
    config.set_image_id("gemini", image.object_id)
    return image


def build_opencode_image() -> modal.Image:
    with modal.enable_output():
        image = ImageBuilder.build_from_base().with_opencode().build(modal_app=app)
    config.set_image_id("opencode", image.object_id)
    return image


def get_base_image(use_latest: bool = True):
    if use_latest and (base_image_id := config.get_base_image_id()):
        return modal.Image.from_id(base_image_id)
    return build_base_image()


def get_opencode_image(use_latest: bool = True):
    if use_latest and (opencode_image_id := config.get_opencode_image_id()):
        return modal.Image.from_id(opencode_image_id)
    return build_opencode_image()


def get_codex_image(use_latest: bool = True):
    if use_latest and (codex_image_id := config.get_codex_image_id()):
        return modal.Image.from_id(codex_image_id)
    return build_codex_image()


def get_claude_code_image(use_latest: bool = True):
    if use_latest and (claude_code_image_id := config.get_claude_code_image_id()):
        return modal.Image.from_id(claude_code_image_id)
    return build_claude_code_image()


def get_gemini_image(use_latest: bool = True):
    if use_latest and (gemini_image_id := config.get_gemini_image_id()):
        return modal.Image.from_id(gemini_image_id)
    return build_gemini_image()


def _image_id(fn):
    @wraps(fn)
    def wrapper(*args, **kwargs):
        return {"image_id": fn(*args, **kwargs).object_id}

    return wrapper


def main():
    import fire

    from .dockerfile_generator import (
        build_base_dockerfile,
        build_base_with_ssh_dockerfile,
        build_claude_code_dockerfile,
        build_codex_dockerfile,
        build_gemini_dockerfile,
        build_opencode_dockerfile,
    )

    fire.Fire(
        {
            "get": {
                "base": _image_id(get_base_image),
                "codex": _image_id(get_codex_image),
                "claude_code": _image_id(get_claude_code_image),
                "gemini": _image_id(get_gemini_image),
                "opencode": _image_id(get_opencode_image),
            },
            "build": {
                "base": _image_id(build_base_image),
                "codex": _image_id(build_codex_image),
                "claude_code": _image_id(build_claude_code_image),
                "gemini": _image_id(build_gemini_image),
                "opencode": _image_id(build_opencode_image),
            },
            "set": {
                "base": config.set_base_image_id,
                "codex": config.set_codex_image_id,
                "claude_code": config.set_claude_code_image_id,
                "gemini": config.set_gemini_image_id,
                "opencode": config.set_opencode_image_id,
            },
            "dockerfile": {
                "base": build_base_dockerfile,
                "base_with_ssh": build_base_with_ssh_dockerfile,
                "codex": build_codex_dockerfile,
                "claude_code": build_claude_code_dockerfile,
                "gemini": build_gemini_dockerfile,
                "opencode": build_opencode_dockerfile,
            },
        }
    )


if __name__ == "__main__":
    main()
