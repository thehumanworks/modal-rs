You are a coding agent working in the repo: /Users/mish/workspaces/experiments/modal-rs-parity-iter2

You have **zero prior context**. Start by reading all applicable AGENTS.md files:
- /Users/mish/workspaces/experiments/modal-rs-parity-iter2/AGENTS.md

Goal: implement **TUI-001** (volume file actions: copy/download) ONLY. Avoid CLI work (handled by another session).

Scope (decision‑complete spec):

1) Key bindings in Volume Browser
- When a **file** is selected in the volume browser:
  - `c` copies the file contents to clipboard (macOS only, via `pbcopy`).
  - `d` downloads the file to a local destination.
- When a **directory** is selected:
  - `d` downloads recursively, mirroring the directory tree locally.
- Keep existing navigation keys unchanged.
- Add these actions to footer hints.

2) Clipboard (macOS)
- Implement clipboard copy by spawning `pbcopy` and writing bytes to stdin.
- Only copy if file is UTF‑8 (match viewer behavior). If non‑UTF8/binary, set status message: "Binary content not copied".
- If file is too large (larger than preview limit), show status: "File too large to copy".

3) Download behavior
- Prompt for a destination path when `d` is pressed:
  - File: prompt text like `Download file to: <path>`
  - Directory: prompt text like `Download directory to: <path>`
- If the user submits an empty path, default to current directory.
- For directories, mirror the full tree under the destination root.
- If a file already exists and no overwrite is requested, surface an error in status message.
  (You may add a `--force` style toggle later, but for now just error.)

4) Backend plumbing
- Add new `AppCommand`/`BackendEvent` variants for:
  - Copy file (volume_id + path)
  - Download file (volume_id + path + local_destination)
  - Download directory recursively (volume_id + path + local_destination)
- Implement backend functions:
  - Copy: fetch bytes (using `VolumeService::get_file_by_id`) then `pbcopy`.
  - Download file: fetch bytes and write to local path.
  - Download directory: use `VolumeService::list_files` with `recursive=true`, then download each file by ID, preserving relative paths.
- Use existing volume ID from browser state; do NOT require volume name.

5) App/UI wiring
- Extend `InputMode` to capture download destination (file vs dir).
- For file downloads, re-use existing volume preview path data (`path_slash`).
- Update UI footer hints for Volume browser and viewer:
  - Example: `c: copy | d: download | j/k: move | left/backspace: up | esc: volumes`.
- Update `status_message` on success or errors.

6) Tests
- Add unit tests in `msh/src/tui/app.rs` for:
  - Pressing `c` on a file queues the copy command.
  - Pressing `d` on a directory queues a recursive download command.
  - InputMode for download prompts stores destination and queues the right command.
- Keep tests deterministic and offline.

Files you will likely touch:
- `msh/src/tui/app.rs`
- `msh/src/tui/backend.rs`
- `msh/src/tui/mod.rs`
- `msh/src/tui/ui.rs`
- `tasks/ROADMAP.md` (mark TUI-001 as [~] or [x] if completed)

Testing requirements (per AGENTS.md):
- Run `cargo fmt --all`
- Run `cargo clippy -p modal-rs -- -D warnings` (only if you touch modal-rs; otherwise skip)
- Run `cargo test -p msh`

Constraints:
- Do NOT edit CLI files (commands/cli/main/cli_tests) — those are handled elsewhere.
- No new cross‑platform clipboard library; use `pbcopy` only.
- Avoid non-ASCII in source unless already present.

Deliverable:
- Fully implemented TUI file actions with updated hints and tests.
- Update `tasks/ROADMAP.md` status for TUI-001.
- Summarize key changes and test output in final response.
