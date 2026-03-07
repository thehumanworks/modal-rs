# Colored Output Rules For modalrs

## Upstream sources

- `colored` README: [GitHub](https://github.com/mackwic/colored/blob/master/README.md)

## Local sources

- `/Users/mish/sandboxes/modal-rs/crates/agi/src/cli.rs`
- `/Users/mish/sandboxes/modal-rs/crates/modalrs-cli/src/cli.rs`

## Baseline policy

- `colored::control::set_override(std::io::stdout().is_terminal())` is the baseline auto-color rule.
- `--color=always|never|auto` controls the override explicitly.
- JSON output is always plain text.
- Ratatui output is styled with Ratatui only.

## Recommended usage

- State labels: color only the state string.
- Mutation confirmations: color the leading verb (`created`, `deleted`, `stopped`, `uploaded`).
- Table headers: cyan + bold is enough.
- Prompt text: keep plain unless the prompt is a warning.

## Avoid

- Coloring full JSON blobs.
- Storing colored strings in shared ops-layer structs.
- Re-coloring the same message multiple times in nested helpers.
