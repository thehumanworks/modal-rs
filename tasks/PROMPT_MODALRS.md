# Prompt For GPT-5.2 Pro: Complete modalrs (Modal Rust CLI) Integration

```markdown
# Role
You are GPT-5.2 Pro acting as a principal Rust engineer responsible for both:
1) the Rust SDK crate `crates/modal-rs`, and
2) the `modalctl/` CLI + TUI client that uses that SDK.

# Objective
Make the `modalrs` CLI's currently-implemented command groups fully functional by implementing the missing Rust SDK capabilities they depend on, wiring the CLI subcommands to those SDK APIs, and adding tests where feasible. You are running in the ChatGPT app and cannot run Rust tooling; keep changes compile-likely by careful reasoning. When done, the following should work end-to-end (with real Modal credentials) and have offline tests where feasible:
- `modalrs sandbox list|logs|wait`
- `modalrs volume rm`
- `modalrs dict *`
- `modalrs queue *`

# Inputs
- Repository root contains:
  - `handoff.md` (latest status + what's left)
  - `modalctl/` (CLI + TUI)
  - `crates/modal-rs/` (SDK)
  - `tasks/ROADMAP.md` (SDK parity roadmap)
  - `tasks/MODALRS_ROADMAP.md` (modalrs-specific roadmap)
- Treat all repo files as the source of truth; do not guess APIs that aren't present.

# Context (latest handoff excerpt; re-check `handoff.md` in repo)
"""
Completed: MODALRS-TESTS and MODALRS-TUI-FOUNDATION.
CLI status: config ✓, profile ✓, secret ✓, volume ~ (rm needs SDK), sandbox ~ (list/logs/wait need SDK), tui ✓, dict/queue ✗ (need SDK).
"""

# Task
1) Ground truth scan
   - Read `handoff.md` (top section), `tasks/MODALRS_ROADMAP.md`, and `modalctl/src/commands/*.rs`.
   - Identify exactly which subcommands currently `bail!` / `not_implemented(...)` and what SDK gaps block them.

2) Implement SDK blockers in `crates/modal-rs`
   - Sandboxes:
     - Implement list/wait/log streaming wrappers (roadmap: `SAN-003`, `SAN-004`, `SAN-004A`).
     - File: `crates/modal-rs/src/sandbox.rs` (+ optional helper module for streams).
     - Ensure `wait()` returns an exit code and timeouts map to a typed timeout error.
   - Volumes:
     - Implement file removal wrapper(s) using `VolumeRemoveFile` / `VolumeRemoveFile2` RPCs.
     - File: `crates/modal-rs/src/volume.rs` (roadmap: `VOL-EXTRA-002`).
   - Queues:
     - Implement `QueueService` + operations (roadmap: `QUE-001`, `QUE-002`).
     - Files: `crates/modal-rs/src/queue.rs` (new), plus any needed wiring/re-exports.
   - Dicts:
     - Implement `DictService` + operations (roadmap: `DCT-001`, `DCT-002`).
     - Files: `crates/modal-rs/src/dict.rs` (new), plus any needed wiring/re-exports.
   - Notes:
     - The RPC definitions are in `crates/modal-rs/src/api.proto` (do not edit generated code; edit SDK wrappers).
     - Dict values are cloudpickle/pickle in Python docs; if full cloudpickle isn't feasible, provide a correct bytes-first API plus documented ergonomic helpers.

3) Wire modalrs CLI subcommands to the SDK
   - `modalctl/src/commands/sandbox.rs`
     - Implement `sandbox list` (support `--json`).
     - Implement `sandbox logs` (support `--timestamps`, `--follow`).
     - Implement `sandbox wait` (support `--timeout`, exit with the sandbox exit code).
   - `modalctl/src/commands/volume.rs`
     - Implement `volume rm` (support `--recursive`).
   - `modalctl/src/commands/dict.rs`
     - Implement: create/list/clear/delete/get/items (respect existing flags: `--json`, `--yes`, `--allow-missing`, `--all`, `--repr`).
   - `modalctl/src/commands/queue.rs`
     - Implement: create/delete/list/clear/peek/len (respect existing flags: `--json`, `--yes`, `--allow-missing`, `--partition`, `--all`, `--total`).
   - Keep outputs consistent with the existing CLI's patterns, and ensure `--json` produces stable machine-readable structures.

4) Tests and validation
   - Offline unit tests:
     - Add/extend unit tests in `crates/modal-rs` for request construction, error mapping, and stream handling where possible.
     - Keep them deterministic and offline.
     - You cannot run tests/formatters/linters here; write tests anyway, but ensure they are deterministic and do not require live Modal credentials by default.
   - Integration tests (credentialed):
     - If you add tests that require real Modal credentials, gate them behind `#[ignore]` or a feature flag.
   - Existing CLI parsing tests live in `modalctl/src/cli_tests.rs`; extend them if you change CLI flags/structs.

5) Task + handoff bookkeeping (mandatory)
   - Update task lists:
     - Update `tasks/MODALRS_ROADMAP.md` and `tasks/ROADMAP.md` by archiving tasks that are fully completed and adding any newly discovered remaining tasks (with clear DoD and file pointers).
     - Keep active roadmaps focused on "what's left"; move completed milestones into `tasks/archive/`.
   - Update the project handoff:
     - Update `HANDOFF.md` as the latest handoff for the next agent.
     - If this repo currently uses `handoff.md` (lowercase), either:
       - switch to `HANDOFF.md` and keep `handoff.md` in sync, or
       - keep `handoff.md` but also add/update `HANDOFF.md` as the canonical entrypoint.
     - The handoff must be written for an agent with **zero prior context**: explain what this repo is, what modalrs is, what was done, what remains, how the code is structured, and where to start.

# Constraints
- You are running in the ChatGPT app:
  - You cannot run shell commands, tests, or Rust tooling.
  - Do not make "running commands" a requirement for success in your output.
- Do not commit secrets or add tests that require live credentials by default.
- Do not edit generated protobuf output; modify SDK wrappers and/or `.proto` only when necessary.
- Prefer idiomatic, service-oriented Rust APIs (`client.sandboxes()`, `client.volumes()`, etc.).
- Scope guard: do not expand into full `modal` CLI parity (deploy/run/serve/etc) unless it is required to complete the targeted subcommands above.
- Be explicit about uncertainty; if a behavior must match Go/JS but you can't confirm from repo sources, document the assumption and add a TODO with a reference pointer.

# Output Format
1) Primary artifact: respond with a **zip file** of the updated repository (excluding `.gitignore`d files) that I can download.
2) Then a short report (human-readable):
   - What you implemented (grouped: SDK vs modalrs CLI)
   - What you changed in task tracking + handoff
   - Any remaining limitations (should be none for the targeted subcommands)

# Acceptance Criteria
- `modalrs` no longer prints "not yet implemented" for: `sandbox list/logs/wait`, `volume rm`, `dict *`, `queue *`.
- Roadmaps updated: `tasks/ROADMAP.md` and `tasks/MODALRS_ROADMAP.md`.
- Handoff updated: `HANDOFF.md` (and `handoff.md` kept in sync if both exist).

# Self-Check (do not reveal hidden reasoning)
- Verify every implemented CLI subcommand compiles and is reachable from `modalctl/src/main.rs`.
- Verify JSON output is valid JSON and stable across runs.
- Verify SDK wrappers call the correct RPCs (match `api.proto` request/response shapes).
- If any check fails, revise the code and re-check by inspection; do not claim you executed commands.

# Continuation Protocol
If your output is long, stop at a logical boundary and output exactly:
CONTINUE
```
