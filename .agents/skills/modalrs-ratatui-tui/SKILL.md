---
name: modalrs-ratatui-tui
description: Build or refine the `modalrs tui` fullscreen console with Ratatui. Use when changing layout, panes, command palette, detail/log views, app state, render code, or Ratatui tests in `crates/modalrs-cli/src/tui`.
---

# Modalrs Ratatui TUI

Follow a small-state, event-loop-driven Ratatui architecture.

## Workflow

1. Read [`references/sources.md`](references/sources.md).
2. Keep TUI state in a dedicated app struct or module-local state type.
3. Separate:
  - state mutation
  - data refresh from `ops`
  - rendering
4. Keep the UI shaped around:
  - header
  - left resource navigation
  - main detail/log pane
  - footer key hints
  - command palette overlay
5. Use Ratatui widgets and styles only; do not mix `colored` output into the TUI.

## Testing

- Add state-machine tests for navigation and mode transitions.
- Add render tests with `TestBackend` for major panes and overlays.
- Prefer tests that assert the screen can render without panicking plus a few buffer-content checks for titles or key labels.

## Rules

- Reuse `ops` for all Modal interactions.
- Keep shell handoff explicit: restore terminal, run shell, re-init terminal, resume app state.
- Keep the TUI responsive by polling events on a short interval and refreshing logs separately from key handling.

## References

- Source list and patterns: [`references/sources.md`](references/sources.md)
