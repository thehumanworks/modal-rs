---
name: rust-cli-clap-colored
description: Build and evolve Rust command-line interfaces using `clap` (derive and builder APIs) and `colored` (terminal styling and color control). Use when tasks involve CLI argument design, subcommands, typed parsing/validation, env-driven defaults, shell completions, or consistent colored UX in terminal output.
---

# Rust CLI with clap + colored

## Overview

Implement robust Rust CLIs with `clap` for parsing and command structure, and `colored` for readable terminal output. Keep parsing semantics deterministic, error messages actionable, and coloring behavior safe for different terminal environments.

## Workflow

1. Model command structure with `clap`:
- Use derive API (`Parser`, `Subcommand`, `Args`) by default for static command trees.
- Use builder API (`Command`, `Arg`, `ArgGroup`) when commands/args are dynamic at runtime.
- Encode relations (`requires`, groups, mutually exclusive choices) in parser definitions, not in post-parse manual checks.

2. Choose parsing strategy:
- Prefer strongly typed fields (`PathBuf`, `IpAddr`, `u16`, enums).
- Use `value_parser!(T)` with constraints (for example `.range(1..)`) for validation.
- Use `ValueEnum` for bounded enum options and predictable help text.
- For complex values (e.g. `KEY=VALUE`), use custom parser functions or `TypedValueParser`.

3. Implement dispatch:
- Parse once at entrypoint, then route to subcommand handlers.
- Keep handler logic separate from parser struct definitions.

4. Add `colored` output policy:
- Use `Colorize` methods for informational / success / warning / error rendering.
- Use `control::set_override(true/false)` only when explicit app policy requires forcing color behavior.
- For runtime control, respect environment semantics (`CLICOLOR_FORCE`, `NO_COLOR`, `CLICOLOR`) rather than hard-forcing styles globally.

5. Add UX polish:
- Add shell completions with `clap_complete` if CLI is user-facing.
- Keep help text concise and aligned with command intent.

## Decision Guide

- Use derive API when command grammar is known at compile time.
- Use builder API when command definitions depend on runtime data.
- Use `stream` output paths for long-running operations and `exec` output paths for short atomic commands.
- Use `colored` for semantic emphasis only; avoid over-coloring dense output.

## Reference Files

Load as needed:
- `references/clap.md`: advanced clap patterns and source-backed samples.
- `references/colored.md`: color styling, control behavior, and edge cases.

