# modalrs CLI MVP

## Scope and success criteria

Ship a new workspace crate `crates/modalrs-cli` with a `modalrs` binary that covers the operator-core surface:

- `app`: `list`, `logs`, `history`, `stop`
- `sandbox`: `list`, `create`, `terminate`, `tunnels`, `shell`
- `ssh`: start sandbox `sshd` and print the SSH connection command
- `queue`: `list`, `create`, `delete`, `clear`, `peek`, `len`, `get`, `put`
- `volume`: `list`, `ls`, `get`, `put`, `rm`, `cp`
- `secret`: `list`, `create`, `delete`
- `environment`: `list`, `create`, `update`, `delete`
- `profile`: `current`, `list`, `activate`
- `config`: `show`, `set-environment`
- `token`: `info`, `set`, `new`
- `tui`

The milestone is complete when the crate builds, parser tests pass, and the commands route through a shared `ops` layer instead of embedding Modal calls directly in parser code.

## Milestones

1. Add `crates/modalrs-cli` to the workspace and wire the `modalrs` binary.
2. Implement shared modules:
   - `context` for profile/environment/client resolution and config writes
   - `ops` for Modal calls and serializable view models
   - `cli` for `clap` definitions and text output
3. Port the interactive shell flow from `crates/agi` into `ops::shell`.
4. Implement command handlers for the operator-core families above.
5. Keep queue payloads JSON-only in the CLI surface.

## Verification

- `cargo fmt --all`
- `cargo clippy -p modalrs-cli -- -D warnings`
- `cargo test -p modalrs-cli`
- `cargo build -p modalrs-cli --release`
- `cargo clippy -p modal-rs -- -D warnings`
- `cargo test -p modal-rs`

## Decisions

- Use a new crate instead of extending `crates/agi`.
- Keep `colored` limited to human-readable CLI output.
- Keep `--json` command-local and `--profile` / `--environment` global.
- Exclude Python authoring flows (`deploy`, `serve`, `run`) from this MVP.
