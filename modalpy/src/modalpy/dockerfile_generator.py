"""Convert modal.Image chains to Dockerfiles.

This module provides utilities to convert ImageBuilder chains from image.py
to standard Dockerfiles, enabling local builds or alternative container runtimes.
"""

import shlex
from dataclasses import dataclass, field
from typing import Self

from .image import (
    DEFAULT_APT_PACKAGES,
    DEFAULT_ENV,
    DEFAULT_LANGUAGE_RUNTIMES,
    DEFAULT_WORKDIR,
    LANGUAGE_RUNTIME_COMMANDS,
)


@dataclass
class DockerfileLayer:
    """Represents a single layer in the Dockerfile."""

    commands: list[str] = field(default_factory=list)
    comment: str = ""


@dataclass
class DockerfileSpec:
    """Complete Dockerfile specification."""

    base_image: str = "python:3.12-slim-bookworm"
    layers: list[DockerfileLayer] = field(default_factory=list)

    def render(self) -> str:
        """Render the Dockerfile as a string."""
        lines = [f"FROM {self.base_image}"]

        for layer in self.layers:
            if layer.comment:
                lines.append(f"\n# {layer.comment}")
            lines.extend(layer.commands)

        return "\n".join(lines) + "\n"


class DockerfileBuilder:
    """Builds a Dockerfile from image operations.

    Mirrors the ImageBuilder API but generates Dockerfile commands instead of modal.Image.
    """

    def __init__(self, base_image: str = "python:3.12-slim-bookworm"):
        self._spec = DockerfileSpec(base_image=base_image)

    @property
    def spec(self) -> DockerfileSpec:
        return self._spec

    def render(self) -> str:
        return self._spec.render()

    def with_apt_install(self, packages: list[str] | None = None) -> Self:
        if not packages:
            return self
        package_args = shlex.join(packages)
        self._spec.layers.append(
            DockerfileLayer(
                comment="Install apt packages",
                commands=[
                    "RUN apt-get update && \\",
                    f"    apt-get install -y {package_args} && \\",
                    "    rm -rf /var/lib/apt/lists/*",
                ],
            )
        )
        return self

    def with_env(self, env: dict[str, str] | None = None) -> Self:
        if not env:
            return self
        env_commands = [f"ENV {key}={shlex.quote(val)}" for key, val in env.items()]
        self._spec.layers.append(
            DockerfileLayer(
                comment="Set environment variables",
                commands=env_commands,
            )
        )
        return self

    def with_profile_path(self) -> Self:
        """Add PATH to .profile for interactive shell sessions."""
        self._spec.layers.append(
            DockerfileLayer(
                comment="Add PATH to .profile",
                commands=[
                    "RUN echo 'export PATH=/root/.local/bin:/usr/local/bin:/usr/local/sbin:/usr/local/go/bin:/root/.cargo/bin:$PATH' >> /root/.profile",
                ],
            )
        )
        return self

    def with_language_runtimes(self, languages: list[str] | None = None) -> Self:
        if not languages:
            return self
        for language in languages:
            if language not in LANGUAGE_RUNTIME_COMMANDS:
                continue
            cmds = LANGUAGE_RUNTIME_COMMANDS[language]
            self._spec.layers.append(
                DockerfileLayer(
                    comment=f"Install {language}",
                    commands=[f"RUN {cmd}" for cmd in cmds],
                )
            )
        return self

    def with_run_commands(self, commands: list[str]) -> Self:
        if not commands:
            return self
        self._spec.layers.append(
            DockerfileLayer(
                comment="Run commands",
                commands=[f"RUN {cmd}" for cmd in commands],
            )
        )
        return self

    def with_codex(self) -> Self:
        """Install OpenAI Codex CLI."""
        self._spec.layers.append(
            DockerfileLayer(
                comment="Install OpenAI Codex CLI",
                commands=[
                    "ENV CODEX_HOME=/root/.codex",
                    "RUN npm install -g @openai/codex@alpha && \\",
                    "    mkdir -p /root/.codex",
                ],
            )
        )
        return self

    def with_opencode(self) -> Self:
        """Install Opencode CLI."""
        self._spec.layers.append(
            DockerfileLayer(
                comment="Install Opencode CLI",
                commands=[
                    "ENV PATH=/root/.opencode/bin:$PATH",
                    "RUN bash -lc 'set -euxo pipefail; curl -fsSL https://opencode.ai/install | bash' && \\",
                    "    mkdir -p /root/.opencode && \\",
                    "    ln -s /root/.opencode/bin/opencode /usr/local/bin/opencode && \\",
                    "    chmod +x /usr/local/bin/opencode",
                ],
            )
        )
        return self

    def with_claude_code(self) -> Self:
        """Install Claude Code CLI."""
        self._spec.layers.append(
            DockerfileLayer(
                comment="Install Claude Code CLI",
                commands=[
                    "ENV IS_SANDBOX=1",
                    "RUN npm install -g @anthropic-ai/claude-code@latest && \\",
                    "    mkdir -p /root/.claude",
                ],
            )
        )
        return self

    def with_gemini(self) -> Self:
        """Install Gemini CLI."""
        self._spec.layers.append(
            DockerfileLayer(
                comment="Install Gemini CLI",
                commands=[
                    "ENV IS_SANDBOX=1",
                    "RUN npm install -g @google/gemini-cli@nightly && \\",
                    "    mkdir -p /root/.gemini",
                ],
            )
        )
        return self

    def with_workdir(self, workdir: str | None = None) -> Self:
        if not workdir:
            return self
        self._spec.layers.append(
            DockerfileLayer(
                commands=[f"WORKDIR {shlex.quote(workdir)}"],
            )
        )
        return self

    def with_ssh(self, ssh_pubkeys: list[str] | None = None) -> Self:
        if not ssh_pubkeys:
            return self
        commands = [
            "RUN mkdir -p /run/sshd /root/.ssh && \\",
            "    chmod 700 /root/.ssh",
        ]
        for pubkey in ssh_pubkeys:
            escaped = shlex.quote(pubkey.strip())
            commands.append(f"RUN echo {escaped} >> /root/.ssh/authorized_keys")
        commands.append("RUN chmod 600 /root/.ssh/authorized_keys")
        self._spec.layers.append(
            DockerfileLayer(
                comment="Setup SSH",
                commands=commands,
            )
        )
        return self

    def with_entrypoint(self, entrypoint: list[str]) -> Self:
        args_str = ", ".join(f'"{arg}"' for arg in entrypoint)
        self._spec.layers.append(
            DockerfileLayer(
                commands=[f"ENTRYPOINT [{args_str}]"],
            )
        )
        return self

    def with_pip_install(self, packages: list[str]) -> Self:
        if not packages:
            return self
        package_args = shlex.join(packages)
        self._spec.layers.append(
            DockerfileLayer(
                comment="Install Python packages",
                commands=[f"RUN pip install --no-cache-dir {package_args}"],
            )
        )
        return self


def build_base_dockerfile(
    apt_packages: list[str] | None = None,
    env: dict[str, str] | None = None,
    languages: list[str] | None = None,
    workdir: str | None = None,
) -> str:
    """Generate Dockerfile for base image."""
    return (
        DockerfileBuilder()
        .with_apt_install(packages=apt_packages or DEFAULT_APT_PACKAGES)
        .with_env(env=env or DEFAULT_ENV)
        .with_profile_path()
        .with_language_runtimes(languages=languages or DEFAULT_LANGUAGE_RUNTIMES)
        .with_workdir(workdir=workdir or DEFAULT_WORKDIR)
        .render()
    )


def build_base_with_ssh_dockerfile(
    ssh_pubkeys: list[str],
    apt_packages: list[str] | None = None,
    env: dict[str, str] | None = None,
    languages: list[str] | None = None,
    workdir: str | None = None,
) -> str:
    """Generate Dockerfile for base image with SSH."""
    return (
        DockerfileBuilder()
        .with_apt_install(packages=apt_packages or DEFAULT_APT_PACKAGES)
        .with_env(env=env or DEFAULT_ENV)
        .with_profile_path()
        .with_language_runtimes(languages=languages or DEFAULT_LANGUAGE_RUNTIMES)
        .with_workdir(workdir=workdir or DEFAULT_WORKDIR)
        .with_ssh(ssh_pubkeys=ssh_pubkeys)
        .render()
    )


def build_codex_dockerfile() -> str:
    """Generate Dockerfile for Codex image (extends base)."""
    return (
        DockerfileBuilder()
        .with_apt_install(packages=DEFAULT_APT_PACKAGES)
        .with_env(env=DEFAULT_ENV)
        .with_profile_path()
        .with_language_runtimes(languages=DEFAULT_LANGUAGE_RUNTIMES)
        .with_workdir(workdir=DEFAULT_WORKDIR)
        .with_codex()
        .render()
    )


def build_claude_code_dockerfile() -> str:
    """Generate Dockerfile for Claude Code image (extends base)."""
    return (
        DockerfileBuilder()
        .with_apt_install(packages=DEFAULT_APT_PACKAGES)
        .with_env(env=DEFAULT_ENV)
        .with_profile_path()
        .with_language_runtimes(languages=DEFAULT_LANGUAGE_RUNTIMES)
        .with_workdir(workdir=DEFAULT_WORKDIR)
        .with_claude_code()
        .render()
    )


def build_gemini_dockerfile() -> str:
    """Generate Dockerfile for Gemini image (extends base)."""
    return (
        DockerfileBuilder()
        .with_apt_install(packages=DEFAULT_APT_PACKAGES)
        .with_env(env=DEFAULT_ENV)
        .with_profile_path()
        .with_language_runtimes(languages=DEFAULT_LANGUAGE_RUNTIMES)
        .with_workdir(workdir=DEFAULT_WORKDIR)
        .with_gemini()
        .render()
    )


def build_opencode_dockerfile() -> str:
    """Generate Dockerfile for Opencode image (extends base)."""
    return (
        DockerfileBuilder()
        .with_apt_install(packages=DEFAULT_APT_PACKAGES)
        .with_env(env=DEFAULT_ENV)
        .with_profile_path()
        .with_language_runtimes(languages=DEFAULT_LANGUAGE_RUNTIMES)
        .with_workdir(workdir=DEFAULT_WORKDIR)
        .with_opencode()
        .render()
    )


if __name__ == "__main__":
    import sys

    import fire

    def generate(
        image_type: str = "base",
        output: str | None = None,
    ) -> None:
        """Generate a Dockerfile for the specified image type.

        Args:
            image_type: One of: base, codex, claude_code, gemini, opencode
            output: Output file path (stdout if not specified)
        """
        generators = {
            "base": build_base_dockerfile,
            "codex": build_codex_dockerfile,
            "claude_code": build_claude_code_dockerfile,
            "gemini": build_gemini_dockerfile,
            "opencode": build_opencode_dockerfile,
        }

        if image_type not in generators:
            print(f"Unknown image type: {image_type}", file=sys.stderr)
            print(f"Available types: {', '.join(generators.keys())}", file=sys.stderr)
            sys.exit(1)

        dockerfile = generators[image_type]()

        if output:
            with open(output, "w") as f:
                f.write(dockerfile)
            print(f"Wrote Dockerfile to {output}")
        else:
            print(dockerfile)

    fire.Fire({"generate": generate})
