# Colored Sources

## Local code

- CLI entrypoint and color policy: [cli.rs](/Users/mish/sandboxes/modal-rs/crates/modalrs-cli/src/cli.rs)
- Prior repo pattern using `set_override`: [agi cli](/Users/mish/sandboxes/modal-rs/crates/agi/src/cli.rs)

## Upstream sources

- `colored` README: <https://github.com/mackwic/colored/blob/master/README.md>

## Specific takeaways

- `colored::control::set_override` is the repo-approved hook for `auto|always|never`.
- `colored` respects `NO_COLOR`/`CLICOLOR` conventions, but the CLI should still route explicit `--color` through `set_override`.
- Keep color decisions in CLI presentation code only.
