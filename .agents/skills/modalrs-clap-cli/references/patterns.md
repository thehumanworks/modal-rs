# Clap Patterns For modalrs

## Scope

These are the command-parsing patterns to prefer in `crates/modalrs-cli`.

## Upstream sources

- `clap` derive tutorial: [docs.rs](https://docs.rs/clap/latest/clap/_derive/_tutorial/index.html)
- `clap/examples/git-derive.rs`: [GitHub](https://github.com/clap-rs/clap/blob/master/examples/git-derive.rs)
- `clap/examples/tutorial_derive/03_04_subcommands.rs`: [GitHub](https://github.com/clap-rs/clap/blob/master/examples/tutorial_derive/03_04_subcommands.rs)

## Local source to mirror

- `/Users/mish/sandboxes/modal-rs/crates/agi/src/cli.rs`
- `/Users/mish/sandboxes/modal-rs/crates/modalrs-cli/src/cli.rs`

## Preferred patterns

- Derive-based command trees:
  - Top-level `Cli` with flattened globals.
  - One `*Command` struct per command family.
  - One `*Subcommand` enum per family.
- `ArgGroup` for mutually required alternatives only.
- `ArgAction::Append` for repeatable flags like ports.
- Command-local `--json` flags for list/detail reads.
- Parse tests that lock:
  - required positional arguments,
  - repeated flags,
  - exclusive groups,
  - subcommand dispatch.

## Anti-patterns

- Do not hide multiple behaviors behind boolean switches when a subcommand is clearer.
- Do not add a global `--app`; scope app selection only to commands that need it.
- Do not let JSON and colored output mix.
