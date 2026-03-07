---
name: modalrs-clap-cli
description: Build or refactor the `modalrs` Rust CLI with `clap` derive APIs. Use when adding or changing command trees, shared global args, `Subcommand`/`Args` structs, `ArgGroup` validation, parse tests, or help text in `crates/modalrs-cli`.
---

# Modalrs Clap CLI

Use `clap` derive style throughout `crates/modalrs-cli`.

## Workflow

1. Read [`references/sources.md`](references/sources.md) first.
2. Mirror the repo's current patterns in [`/Users/mish/sandboxes/modal-rs/crates/modalrs-cli/src/cli.rs`](/Users/mish/sandboxes/modal-rs/crates/modalrs-cli/src/cli.rs).
3. Keep global flags on the top-level parser only: `--profile`, `--environment`, `--color`.
4. Model each command family with `Args` + `Subcommand` structs instead of builder-style `Command`.
5. Prefer `ArgGroup` for mutually-dependent options instead of manual validation when `clap` can express it.
6. Add parse coverage with `Cli::parse_from` or `Cli::try_parse_from` for every new command family or argument relation.

## Rules

- Keep `--json` command-local. Do not add a global JSON flag.
- Do not add a global `--app`; scope app identifiers only to commands that need them.
- Keep human-readable help text short and operator-focused.
- Keep command dispatch thin; put Modal calls in `ops`.
- When a command needs interactive terminal behavior, dispatch to `ops::shell` or `tui`, not inline parser code.

## Tests

- Add or update parser tests in the same module as the parser.
- Cover:
  - happy-path parsing
  - required args
  - grouped or conflicting args
  - important defaults

## References

- Upstream and local examples: [`references/sources.md`](references/sources.md)
