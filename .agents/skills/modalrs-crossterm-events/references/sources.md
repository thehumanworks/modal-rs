# Crossterm Sources

## Local code

- TUI event loop and shell handoff: [tui/mod.rs](/Users/mish/sandboxes/modal-rs/crates/modalrs-cli/src/tui/mod.rs)
- Interactive shell implementation: [ops/shell.rs](/Users/mish/sandboxes/modal-rs/crates/modalrs-cli/src/ops/shell.rs)

## Upstream sources

- Crossterm terminal docs: <https://github.com/crossterm-rs/crossterm/blob/master/src/terminal.rs>
- `event-poll-read` example: <https://github.com/crossterm-rs/crossterm/blob/master/examples/event-poll-read.rs>
- `event-stream-tokio` example: <https://github.com/crossterm-rs/crossterm/blob/master/examples/event-stream-tokio.rs>

## Specific takeaways

- `poll` before `read` for responsive loops.
- Raw mode disables normal line handling, so interactive shell handoff must restore the terminal first.
- Alternate screen is appropriate for the TUI, but not for delegated shell sessions.
