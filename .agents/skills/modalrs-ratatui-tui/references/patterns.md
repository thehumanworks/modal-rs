# Ratatui Patterns For modalrs

## Upstream sources

- `ratatui/src/init.rs`: [GitHub](https://github.com/ratatui/ratatui/blob/main/ratatui/src/init.rs)
- `examples/apps/hello-world/src/main.rs`: [GitHub](https://github.com/ratatui/ratatui/blob/main/examples/apps/hello-world/src/main.rs)
- `examples/apps/demo2/src/main.rs`: [GitHub](https://github.com/ratatui/ratatui/blob/main/examples/apps/demo2/src/main.rs)
- `examples/apps/demo2/src/app.rs`: [GitHub](https://github.com/ratatui/ratatui/blob/main/examples/apps/demo2/src/app.rs)

## Local sources

- `/Users/mish/sandboxes/modal-rs/crates/modalrs-cli/src/tui/mod.rs`
- `/Users/mish/sandboxes/modal-rs/.codex/knowledge/ratatui-0.30-notes.md`

## Preferred structure

- One app state struct that owns:
  - current tab,
  - selections,
  - loaded rows,
  - detail text,
  - palette state,
  - log-follow target.
- One `run` function that:
  - initializes Ratatui,
  - drives the event loop,
  - restores the terminal on exit.
- One `render` function that reads state only.

## Testing pattern

- Use `ratatui::backend::TestBackend` for:
  - draw-without-panic checks,
  - tab visibility,
  - palette rendering,
  - selection-dependent layout assumptions.

## Avoid

- Querying Modal inside `render`.
- Mixing terminal lifecycle code into ops-layer helpers.
- Using `colored` in Ratatui text.
