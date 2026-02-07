import os
import shlex
from functools import wraps
from typing import Final, Self
import modal
from . import config
from . import shared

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

DEFAULT_WORKDIR: Final[str] = "/workdir"


class ImageBuilder:
    image: modal.Image

    @staticmethod
    def from_id(image_id: str) -> "ImageBuilder":
        return ImageBuilder(image=modal.Image.from_id(image_id=image_id))

    @staticmethod
    def build_from_base() -> "ImageBuilder":
        base_image_id = config.get_base_image_id()
        if not base_image_id:
            return build_base_image(True).object_id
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

    def with_claude_code(self):
        self.image = self.image.env({"IS_SANDBOX": "1"}).run_commands(
            "npm install -g @anthropic-ai/claude-code@latest", "mkdir -p /root/.claude"
        )
        return self

    def with_cursor_agent(self):
        self.image = self.image.env({"IS_SANDBOX": "1"}).run_commands(
            "curl https://cursor.com/install -fsS | bash",
            "ln -s /root/.local/bin/cursor-agent /usr/local/bin/agent",
            "mkdir -p /root/.cursor-agent",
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
        return self.image.build(modal_app or shared.app())


def build_base_image(
    force_build: bool = False,
) -> modal.Image:
    with modal.enable_output():
        if force_build:
            os.environ["MODAL_FORCE_BUILD"] = "1"
        image = (
            ImageBuilder()
            .with_apt_install(packages=DEFAULT_APT_PACKAGES)
            .with_env(env=DEFAULT_ENV)
            .with_profile_path()
            .with_language_runtimes(languages=DEFAULT_LANGUAGE_RUNTIMES)
            .with_workdir(workdir=DEFAULT_WORKDIR)
            .build(modal_app=shared.app())
        )

        config.set_image_id("base", image.object_id)
        return image


def build_codex_image(force_build: bool = False) -> modal.Image:
    if force_build:
        os.environ["MODAL_FORCE_BUILD"] = "1"
    with modal.enable_output():
        image = (
            ImageBuilder.build_from_base().with_codex().build(modal_app=shared.app())
        )
    config.set_image_id("codex", image.object_id)
    return image


def build_claude_image(force_build: bool = False) -> modal.Image:
    if force_build:
        os.environ["MODAL_FORCE_BUILD"] = "1"
    with modal.enable_output():
        image = (
            ImageBuilder.build_from_base()
            .with_claude_code()
            .build(modal_app=shared.app())
        )
    config.set_image_id("claude", image.object_id)
    return image


def build_cursor_image(force_build: bool = False) -> modal.Image:
    if force_build:
        os.environ["MODAL_FORCE_BUILD"] = "1"
    with modal.enable_output():
        image = (
            ImageBuilder.build_from_base()
            .with_cursor_agent()
            .build(modal_app=shared.app())
        )
    config.set_image_id("cursor", image.object_id)
    return image


def get_base_image(use_latest: bool = True):
    if use_latest and (base_image_id := config.get_base_image_id()):
        return modal.Image.from_id(base_image_id)
    return build_base_image()


def get_codex_image(use_latest: bool = True):
    if use_latest and (codex_image_id := config.get_codex_image_id()):
        return modal.Image.from_id(codex_image_id)
    return build_codex_image()


def get_claude_image(use_latest: bool = True):
    if use_latest and (claude_image_id := config.get_claude_image_id()):
        return modal.Image.from_id(claude_image_id)
    return build_claude_image()


def get_cursor_image(use_latest: bool = True):
    if use_latest and (cursor_image_id := config.get_cursor_image_id()):
        return modal.Image.from_id(cursor_image_id)
    return build_cursor_image()


def _image_id(fn):
    @wraps(fn)
    def wrapper(*args, **kwargs):
        return {"image_id": fn(*args, **kwargs).object_id}

    return wrapper
