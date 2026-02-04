# Image Builder Parity Plan (modal-rs)

**Summary**
Implement a core, chainable Image builder API in `crates/modal-rs` that mirrors the most common Modal Python Image workflows (run/apt/env/workdir/entrypoint/cmd/shell) while keeping `dockerfile_commands` as the escape hatch. Scope excludes local context/mounts, build functions, micromamba, and uv/pip extras in the first pass to keep the change safe and incremental.

**Review Findings (modalpy)**
- `ImageBuilder.build(..., entrypoint: str)` passes a string to `modal.Image.entrypoint`, which expects a list of strings and will raise at runtime. Fix later by accepting `list[str]` or splitting the string before calling into Modal. File: `modalpy/src/modalpy/image.py`.
- `with_ssh` double-quotes SSH keys. `shlex.quote` already returns a quoted string, so wrapping it in single quotes writes the quotes into `authorized_keys`. This will break SSH auth. File: `modalpy/src/modalpy/image.py`.
- `build_base_image_with_ssh` calls `requests.get` without a timeout or `raise_for_status`, which can hang or silently accept error responses. File: `modalpy/src/modalpy/image.py`.

**Cross-SDK Gap Summary (Python vs Rust)**
- Python supports rich builder methods (`apt_install`, `run_commands`, `env`, `workdir`, `entrypoint`, `cmd`, `shell`) and convenience methods for pip installs, local mounts, `from_dockerfile`, registry auth helpers, and build-function images.
- Rust currently exposes only `Image::from_id`, `Image::from_registry`, and `Image::dockerfile_commands`, plus a CLI wrapper that parses a single-stage Dockerfile but does not support context or COPY.
- Modal proto includes fields for `context_files`, `build_args`, `image_registry_config`, and `volume_mounts` that are not surfaced in the Rust API.

**Decisions (Phase 1 Scope)**
- Add a core builder API on `Image` (not a separate builder type) to match the existing chainable `dockerfile_commands` style.
- Provide both a default convenience method and an “advanced options” variant for operations that need env/secrets/gpu/force_build.
- Defer local context/mounts, build-function images, micromamba/uv helpers, and registry auth helpers to a later phase.

**Public API Changes**
- New `Image` methods:
  - `run_commands(commands)` and `run_commands_with(commands, options)`.
  - `apt_install(packages)` and `apt_install_with(packages, options)`.
  - `env(vars)`.
  - `workdir(path)`.
  - `entrypoint(args)`.
  - `cmd(args)`.
  - `shell(args)`.
- Reuse `ImageDockerfileCommandsOptions` for the “_with” variants to avoid introducing a new options type.
- Add rustdoc example showing chained usage.

**Implementation Steps**
1. Add a private helper in `crates/modal-rs/src/image.rs` to append a new `ImageLayer` from a list of dockerfile commands plus `ImageDockerfileCommandsOptions`.
2. Implement `run_commands` by translating each command into `RUN <cmd>` dockerfile lines.
3. Implement `apt_install` by generating `RUN apt-get update` and `RUN apt-get install -y <packages>` lines (matching Python’s semantics).
4. Implement `env` by generating `ENV key=value` lines with shell-quoting for values.
5. Implement `workdir`, `entrypoint`, `cmd`, and `shell` by generating `WORKDIR`, `ENTRYPOINT`, `CMD`, and `SHELL` dockerfile directives respectively, with list validation for args.
6. Add a rustdoc example for `Image` that demonstrates a chainable builder flow and uses `Image::from_registry` as the base.
7. Add unit tests in `image.rs` that assert the generated layer commands for each new method.
8. Document follow-on phase ideas in `tasks/ROADMAP.md` (context files, build args, registry auth helpers, from_dockerfile, add_local_*).

**Example Usage (Rustdoc snippet)**
```rust
use modal_rs::{Image, ImageDockerfileCommandsOptions};

let image = Image::from_registry("python:3.12-slim")
    .apt_install(["git", "curl"])
    .env([("APP_ENV".to_string(), "prod".to_string())].into_iter().collect())
    .workdir("/app")
    .run_commands(["pip install -U pip", "pip install -r requirements.txt"])
    .entrypoint(["python", "main.py"]);

// Later: build via Image::build with a Modal client/app
```

**Tests**
- `run_commands` generates `FROM base` + `RUN` lines in order.
- `apt_install` generates update + install commands and no-op on empty input.
- `env` rejects non-string values and produces `ENV` lines.
- `workdir`, `entrypoint`, `cmd`, `shell` emit correct dockerfile directives.
- Ensure `dockerfile_commands` validation still rejects local `COPY` commands.

**Assumptions**
- Phase 1 does not handle local build context or COPY of local files.
- Base image selection remains `Image::from_registry` in Rust; no `debian_slim` convenience yet.
- Existing `ImageDockerfileCommandsOptions` is sufficient for per-layer env/secrets/gpu/force_build settings.
