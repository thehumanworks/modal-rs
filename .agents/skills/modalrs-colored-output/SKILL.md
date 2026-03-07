---
name: modalrs-colored-output
description: Style the human-readable `modalrs` CLI output with `colored` while keeping JSON and TUI output ANSI-free. Use when changing terminal colors, labels, emphasis, or color enablement policy in `crates/modalrs-cli`.
---

# Modalrs Colored Output

Use `colored` only for human-readable CLI output.

## Rules

- Never color JSON output.
- Never use `colored` inside the Ratatui TUI; Ratatui owns TUI styling.
- Set color enablement once at CLI startup with `colored::control::set_override(...)`.
- Keep colors semantic and sparse:
  - green: success identifiers
  - yellow: warnings or destructive confirmations
  - cyan: object ids or navigation emphasis
- Prefer plain alignment and spacing over excessive color.

## Workflow

1. Read [`references/sources.md`](references/sources.md).
2. Update color policy in [`/Users/mish/sandboxes/modal-rs/crates/modalrs-cli/src/cli.rs`](/Users/mish/sandboxes/modal-rs/crates/modalrs-cli/src/cli.rs).
3. Confirm `--color=auto|always|never` behavior still works.
4. Check that `--json` output remains plain text with no ANSI escapes.

## References

- Guidance and source list: [`references/sources.md`](references/sources.md)
