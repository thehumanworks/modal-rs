# CLI alias storage research (2026-02-03)

Goal: add a CLI alias feature without breaking existing Modal config parsing.

## Findings
- The SDK config parser in `crates/modal-rs/src/utils/config.rs` treats every top-level TOML table as a profile.
- Adding a new top-level `[aliases]` table to `~/.modal.toml` would be parsed as a profile and fail because required fields are missing.
- `set_default_environment` and `activate_profile` reserialize the config, so unknown fields would be dropped unless the SDK struct is extended.

## Decision
Store aliases in a separate CLI-local config file (XDG-style) instead of `~/.modal.toml`.

Proposed path:
- `MODALRS_ALIAS_PATH` if set.
- Else: `$XDG_CONFIG_HOME/modalrs/aliases.toml`.
- Else: `$HOME/.config/modalrs/aliases.toml`.

This avoids cross-cutting changes to the SDK config format and keeps alias behavior scoped to the CLI.
