# Clap Sources

Use these references when changing the `modalrs` command tree.

## Local code

- Current parser: [cli.rs](/Users/mish/sandboxes/modal-rs/crates/modalrs-cli/src/cli.rs)
- Prior repo example: [agi cli](/Users/mish/sandboxes/modal-rs/crates/agi/src/cli.rs)

## Upstream sources

- `clap` derive tutorial: <https://docs.rs/clap/latest/clap/_derive/_tutorial/index.html>
- `git-derive` example: <https://github.com/clap-rs/clap/blob/master/examples/git-derive.rs>
- `03_04_subcommands` derive example: <https://github.com/clap-rs/clap/blob/master/examples/tutorial_derive/03_04_subcommands.rs>

## Patterns to copy

- Use `#[derive(Parser)]`, `#[derive(Subcommand)]`, and `#[derive(Args)]`.
- Keep related subcommands nested under family structs.
- Use `value_parser!(u32).range(...)` for bounded numeric ports.
- Use `ArgGroup` when a command needs "one of these fields must be present".
- Prefer parser tests over ad hoc runtime checks when validating CLI shape.
