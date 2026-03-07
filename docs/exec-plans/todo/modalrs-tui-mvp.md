# modalrs TUI MVP

## Scope and success criteria

Ship `modalrs tui` as a fullscreen Ratatui console backed by the same `ops` layer as the CLI. The MVP should provide:

- dedicated panes for `Apps`, `Sandboxes`, `Queues`, and `Volumes`
- a header, footer, and a details/log pane
- a command palette for lower-frequency admin actions
- live app and sandbox log streaming into the details pane
- sandbox shell handoff with terminal restore/re-init

The milestone is complete when the TUI renders, navigates, refreshes data, and its tests pass.

## Milestones

1. Implement `crates/modalrs-cli/src/tui/mod.rs` with:
   - app state
   - event loop
   - rendering
   - command palette
2. Use Ratatui for layout/styling and Crossterm for event polling.
3. Route all data access and mutations through `ops`.
4. Support command-palette actions for:
   - refresh
   - profile/config/token inspection
   - environment/secret inspection
   - queue get/put on the selected queue
   - volume listing on the selected volume
   - shell on the selected sandbox
5. Add state-machine and `TestBackend` render tests.

## Verification

- `cargo test -p modalrs-cli tui::`
- `cargo test -p modalrs-cli`
- Manually run `cargo run -p modalrs-cli -- tui`

## Decisions

- Treat the TUI as an operator console, not a replacement for every CLI subcommand.
- Keep `colored` out of the TUI entirely.
- Restore the terminal before shell handoff and re-init it afterward.
