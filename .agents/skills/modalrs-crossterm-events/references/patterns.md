# Crossterm Event And Lifecycle Patterns For modalrs

## Upstream sources

- Crossterm terminal docs: [GitHub](https://github.com/crossterm-rs/crossterm/blob/master/src/terminal.rs)
- `examples/event-poll-read.rs`: [GitHub](https://github.com/crossterm-rs/crossterm/blob/master/examples/event-poll-read.rs)
- `examples/event-stream-tokio.rs`: [GitHub](https://github.com/crossterm-rs/crossterm/blob/master/examples/event-stream-tokio.rs)

## Local sources

- `/Users/mish/sandboxes/modal-rs/crates/modalrs-cli/src/tui/mod.rs`
- `/Users/mish/sandboxes/modal-rs/crates/modalrs-cli/src/ops/shell.rs`

## Preferred modalrs pattern

- TUI loop:
  - `event::poll(Duration::from_millis(...))`
  - `event::read()`
  - handle only `KeyEventKind::Press`
- Shell handoff:
  - restore Ratatui terminal,
  - run shell session,
  - reinitialize Ratatui,
  - refresh TUI state.

## Avoid

- Mixing Crossterm raw-mode control into the generic ops module.
- Keeping the TUI in alternate-screen mode while a shell session is active.
- Replacing `poll/read` with `EventStream` in the MVP without a concrete async requirement.
