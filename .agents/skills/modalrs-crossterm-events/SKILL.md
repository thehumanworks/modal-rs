---
name: modalrs-crossterm-events
description: Handle `modalrs` terminal lifecycle and Crossterm event processing safely. Use when changing raw mode, event polling, alternate-screen setup/teardown, resize handling, or shell suspend/resume behavior in the `modalrs` TUI.
---

# Modalrs Crossterm Events

Use Crossterm for terminal lifecycle and key-event polling around the Ratatui app.

## Workflow

1. Read [`references/sources.md`](references/sources.md).
2. Keep event handling in one place in the TUI loop.
3. Match only key press events for commands; ignore release/repeat noise unless explicitly needed.
4. Keep suspend/resume logic symmetrical:
  - restore terminal
  - run external interactive action
  - re-init terminal
  - continue the same app state

## Rules

- Avoid blocking reads without `poll`.
- Handle `Esc`, `Tab`, arrows, and typed palette input explicitly.
- Keep raw-mode/alternate-screen cleanup robust on every exit path.
- If an interactive shell is launched, restore the terminal before invoking it.

## References

- Source list and examples: [`references/sources.md`](references/sources.md)
