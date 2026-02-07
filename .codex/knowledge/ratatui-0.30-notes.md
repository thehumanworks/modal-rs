# Ratatui 0.30 Notes (modalrs TUI)

Sources:
- https://docs.rs/ratatui/latest/ratatui/
- https://docs.rs/ratatui/latest/ratatui/fn.run.html
- https://docs.rs/ratatui/latest/ratatui/fn.init.html
- https://docs.rs/ratatui/latest/ratatui/fn.restore.html
- https://docs.rs/ratatui/latest/ratatui/type.DefaultTerminal.html
- https://docs.rs/ratatui/latest/ratatui/struct.Terminal.html
- https://ratatui.rs/concepts/hello-world/

Key points (for 0.30.x):
- Prefer `ratatui::run` as the entrypoint for most apps; it wraps terminal init/restore and runs a closure with a `DefaultTerminal`.
- `ratatui::init` / `ratatui::restore` are still available for manual lifecycle control when needed.
- `DefaultTerminal` is a convenience alias for a `Terminal` using the Crossterm backend.
- `Terminal::draw` is the per-frame render entry; immediate-mode UIs should render from current app state each frame and redraw on resize.
