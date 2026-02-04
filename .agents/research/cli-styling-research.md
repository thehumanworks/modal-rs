# CLI styling research (2026-02-03)

Goal: pick a lightweight Rust library for colored/styled CLI output with sane TTY and NO_COLOR behavior.

## Confidence metrics (CM)
- CM1: Identify a lightweight styling crate with minimal deps and common ANSI styling APIs. (met)
- CM2: Confirm TTY/NO_COLOR gating behavior is supported. (met)
- CM3: Compare at least one alternative to ensure tradeoffs are understood. (met)

## Knowledge required (KR)
- KR1: Feature set for a candidate styling crate (colors, bold, dim, underline).
- KR2: Behavior on non-TTY and NO_COLOR/FORCE_COLOR.
- KR3: Relative complexity of alternatives.

## Knowledge gaps (KG)
- None remaining for the current decision.

Stop condition: |KG|/|KR| < 10%.
Current: 0/3 = 0%. Stop condition met.

## Findings

### owo-colors (repo: `owo-colors/owo-colors`)
- Zero-allocation, no_std-compatible, minimal API surface.
- Provides color + style helpers via the `OwoColorize` trait (bold, dim, underline, fg/bg colors).
- Optional `supports-colors` feature adds terminal capability checks and respects NO_COLOR / FORCE_COLOR.
- TTY-aware styling via `if_supports_color(Stream::Stdout | Stream::Stderr, ..)`.
- MSRV 1.70+, no extra dependencies by default.

### anstyle / anstream (repo: `rust-cli/anstyle`)
- Larger multi-crate workspace: anstyle types + anstream for colored output + adapters.
- Useful if we need a shared style model across multiple backends (termcolor/crossterm/etc).
- Heavier than needed for basic CLI styling in modalrs.

## Decision
Use `owo-colors` with the `supports-colors` feature for simple, minimal, TTY-aware styling. It keeps output clean in non-TTY contexts and respects NO_COLOR without additional plumbing.

## Implementation notes
- Use `if_supports_color` to avoid emitting ANSI codes when stdout/stderr is not a TTY.
- Keep machine-readable outputs (IDs, JSON) untouched.
- Prefer minimal, reusable helpers (headers, separators, labels, status lines) to keep output consistent.
