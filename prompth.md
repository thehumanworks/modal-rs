You are in a fresh Codex session with no prior context. Work in repo `/Users/mish/workspaces/experiments/modal-rs`.

Goal
Implement a Python-style chainable Image builder in the Rust SDK (`crates/modal-rs`), with tests and docs updated. Use the existing plan if present, and take the task from 0 to completion with high standards.

Must-follow instructions
- Read all applicable `AGENTS.md` files first (repo root, `crates/modal-rs/AGENTS.md`, `modalrs/AGENTS.md` if needed).
- This repo is a Rust workspace; follow the standard workflow from `AGENTS.md`.
- Use the `wit` skill to inspect the upstream Python SDK (`modal-labs/modal-client`) for Image abstractions and parity.
- Use `.codex/prompts/prime.md` priming methodology when research is needed (CM/KR/KG stop condition).
- Update docs/roadmap when behavior or expectations change.
- Run: `cargo fmt --all`, `cargo clippy -p modal-rs -- -D warnings`, `cargo test -p modal-rs`, `cargo build -p modal-rs --release`.

What to build
- Add core chainable builder methods on `Image` in `crates/modal-rs/src/image.rs` to mirror the most common Python Image flows:
  - `run_commands` (+ `run_commands_with`)
  - `apt_install` (+ `apt_install_with`)
  - `env`
  - `workdir`
  - `entrypoint`
  - `cmd`
  - `shell`
- Keep `dockerfile_commands` as the low-level escape hatch.
- Use `ImageDockerfileCommandsOptions` for the “with” variants (env/secrets/gpu/force_build), to avoid new options types.
- Add a rustdoc usage example for the new builder style.
- Add unit tests in `image.rs` that assert generated dockerfile commands for each method.
- Update `tasks/ROADMAP.md` to reflect implemented Image builder parity and add follow-ups for deferred features.

Deferred (do NOT implement in this pass unless required by tests)
- Local context/mounts, `from_dockerfile`, `add_local_*`, build-function images, micromamba, uv/pip install helpers, registry auth helpers.

Additional review (do not fix unless asked)
- Review `modalpy/src/modalpy/image.py` for correctness; note any bugs in your response.

Suggested execution order
1. Inspect local `crates/modal-rs/src/image.rs`, `modalrs/src/commands/image.rs`, and `tasks/ROADMAP.md`.
2. Use `wit` to inspect `modal-labs/modal-client` `modal/image.py` for method parity and behavior.
3. Implement the builder methods and tests.
4. Add rustdoc example.
5. Update `tasks/ROADMAP.md`.
6. Run the required cargo commands.

Output expectations
- Provide a concise summary of changes with file references.
- Call out tests run and results.
- Mention any notable parity gaps you left for follow-up.
- If you identify bugs in the Python helper code, list them as review findings with file references.
