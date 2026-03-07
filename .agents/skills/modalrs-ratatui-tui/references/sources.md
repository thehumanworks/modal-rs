# Ratatui Sources

## Local code

- Current TUI: [tui/mod.rs](/Users/mish/sandboxes/modal-rs/crates/modalrs-cli/src/tui/mod.rs)
- Shared operations for views/actions: [ops/mod.rs](/Users/mish/sandboxes/modal-rs/crates/modalrs-cli/src/ops/mod.rs)

## Upstream sources

- Ratatui init/restore convenience APIs: <https://github.com/ratatui/ratatui/blob/main/ratatui/src/init.rs>
- Hello world example: <https://github.com/ratatui/ratatui/blob/main/examples/apps/hello-world/src/main.rs>
- Demo2 app state/render loop: <https://github.com/ratatui/ratatui/blob/main/examples/apps/demo2/src/app.rs>
- Demo2 main terminal setup: <https://github.com/ratatui/ratatui/blob/main/examples/apps/demo2/src/main.rs>

## Testing references

- `TestBackend` usage appears throughout Ratatui tests and docs:
  - <https://github.com/ratatui/ratatui/search?q=TestBackend>

## Specific takeaways

- Keep render code pure over current state.
- Use a single app state struct and narrow helper methods.
- Use `TestBackend` for render coverage instead of terminal integration tests.
