# modalrs MVP Skills

## Scope and success criteria

Create and maintain four project-scoped skills under `.agents/skills/` so future agents can modify the `modalrs` CLI and TUI without re-researching the upstream libraries. The plan is complete when each skill has:

- a valid `SKILL.md` with actionable instructions
- `agents/openai.yaml`
- at least one reference file pointing at the local and upstream sources the skill depends on
- passing `quick_validate.py`

## Milestones

1. Create `.agents/skills/` and scaffold:
   - `modalrs-clap-cli`
   - `modalrs-colored-output`
   - `modalrs-ratatui-tui`
   - `modalrs-crossterm-events`
2. Replace scaffold placeholders with repo-specific guidance tied to:
   - `crates/modalrs-cli/src/cli.rs`
   - `crates/modalrs-cli/src/tui/mod.rs`
   - `crates/modalrs-cli/src/ops/mod.rs`
   - `crates/modalrs-cli/src/ops/shell.rs`
3. Add concise `references/sources.md` files that list the local paths and the upstream docs/examples each skill should consult.
4. Validate every skill with:
   - `python /Users/mish/.codex/skills/.system/skill-creator/scripts/quick_validate.py <skill-dir>`

## Verification

- Run `quick_validate.py` for all four skills.
- Manually confirm each skill description is a plain string and clearly states when the skill should trigger.
- Confirm the references files point at the actual local paths in this repo.

## Decision log

- Keep skills short and operational; move source lists into `references/`.
- Use upstream URLs instead of copying large upstream examples into the repo.
