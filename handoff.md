# Latest Handoff

Completed **MSH-TESTS** and **MSH-TUI-FOUNDATION**:

**MSH-TESTS** - Added 39 CLI parsing + JSON output tests in [msh/src/cli_tests.rs](/Users/mish/workspaces/experiments/modal-rs-parity-iter2/msh/src/cli_tests.rs):
- Covers all command groups: secret, volume, sandbox, config, profile, dict, queue, tui
- Global `--env` flag, JSON output structure validation, error cases

**MSH-TUI-FOUNDATION** - Implemented Ratatui scaffolding in [msh/src/tui/](/Users/mish/workspaces/experiments/modal-rs-parity-iter2/msh/src/tui/):
- `app.rs` - App state with 5 screens (Dashboard, Sandboxes, Volumes, Logs, Help)
- `event.rs` - Event handler with 250ms tick, key press/resize handling
- `ui.rs` - Tab header, per-screen body, status footer
- Launch via `msh tui`

**Summary of CLI implementation status:**
| Command Group | Status |
|--------------|--------|
| config       | ✓ |
| profile      | ✓ |
| secret       | ✓ |
| volume       | ~ (rm needs SDK) |
| sandbox      | ~ (list/logs/wait need SDK) |
| tui          | ✓ |
| dict/queue   | ✗ (need SDK) |
| app/deploy/run/etc | ✗ |

---
# Previous Handoff (reference)
```md
# Handoff: MSH-TUI-FOUNDATION Complete

## Completed Tasks

### MSH-BASE-CLI ✓
Built CLI spine with modal-compatible subcommands.

### MSH-CONFIG ✓
Implemented config/env resolution and profile handling.

### MSH-STORAGE (partial) ~
- ✓ `secret list/create/delete`
- ✓ `volume list/create/delete/get/put/cp`
- ✗ `dict *` — SDK missing DictService
- ✗ `queue *` — SDK missing QueueService
- ✗ `volume rm` — SDK missing file removal API

### MSH-SANDBOX-EXT (partial) ~
- ✓ `sandbox create` — With volume mount and optional cwd upload
- ✓ `sandbox terminate` — Terminates by ID
- ✓ `sandbox exec` — Executes command and streams output
- ✗ `sandbox list` — SDK missing SandboxService::list
- ✗ `sandbox logs` — SDK missing log streaming
- ✗ `sandbox wait` — SDK missing wait with exit code return

### MSH-TESTS ✓
Added 39 CLI parsing and JSON output validation tests in `msh/src/cli_tests.rs`:
- CLI argument parsing tests for all implemented commands (secret, volume, sandbox, config, profile, dict, queue, tui)
- Global `--env` flag parsing
- JSON output structure validation tests
- Error cases (missing args, unknown subcommands, unknown flags)

### MSH-TUI-FOUNDATION ✓
Implemented Ratatui TUI scaffolding in `msh/src/tui/`:
- `app.rs` — App state with Screen enum (Dashboard, Sandboxes, Volumes, Logs, Help)
- `event.rs` — Event handler with tick-based polling (250ms), key press filtering, resize handling
- `ui.rs` — Render functions for header (tabs), body (per-screen content), footer (status/hints)
- `mod.rs` — TUI entry point using `ratatui::run`
- Added `msh tui` subcommand to launch the interactive interface
- Keyboard navigation: 1-4/d/s/v/l for screens, q/Esc to quit, ? for help, Ctrl+C force quit

#### What was implemented

1. **`msh sandbox create NAME [options]`**:
   - `--app` — App name (default: msh)
   - `--volume` — Named volume to mount at workdir
   - `--image` — Custom image ID
   - `--workdir` — Working directory / mount path
   - `--timeout` — Sandbox timeout in seconds
   - `--upload-cwd` — Upload current directory to volume before creating

2. **`msh sandbox terminate ID`** — Terminates sandbox by ID

3. **`msh sandbox exec ID CMD...`** — Executes command, prints stdout/stderr, exits with command's exit code

#### Files modified/created

- `msh/src/commands/sandbox.rs` — Implemented sandbox commands

#### Verification

```bash
./target/debug/msh sandbox --help           # ✓ Shows all subcommands
./target/debug/msh sandbox create --help    # ✓ Shows create options
cargo clippy -p msh --no-deps -- -D warnings  # ✓ No warnings
```

---

## Summary of CLI Implementation Status

| Command Group | Status | Notes |
|---------------|--------|-------|
| config        | ✓      | show, set-environment |
| profile       | ✓      | activate, current, list |
| secret        | ✓      | list, create, delete |
| volume        | ~      | list, create, delete, get, put, cp; rm needs SDK |
| sandbox       | ~      | create, terminate, exec; list/logs/wait need SDK |
| app           | ✗      | Not implemented |
| deploy/serve/run | ✗   | Not implemented (requires Python execution) |
| shell/launch  | ✗      | Not implemented |
| container     | ✗      | Not implemented |
| dict/queue    | ✗      | SDK missing services |
| environment   | ✗      | Not implemented |
| token/setup   | ✗      | Not implemented |

---

## Next Task Suggestions

1. **MSH-010 to MSH-014** — Modal operations layer (config resolution, volume ops, sandbox ops, lifecycle tracking, concurrency controls)

2. **MSH-020 to MSH-023** — TUI screens (dashboard data, sandboxes list, volumes browse, logs streaming)

3. **SDK Work** — To unblock more CLI features:
   - QUE-001/QUE-002 for queue commands
```
   - SAN-003 for sandbox list
   - SAN-004/SAN-004A for sandbox wait/logs
