# colored Deep Reference

## TOC

1. Core usage model
2. Dynamic and truecolor APIs
3. Global color-control behavior
4. Environment variable precedence
5. Style composition details
6. Practical integration guidance
7. Source index

## 1. Core usage model

Import `Colorize` and chain styles directly on `&str` / `String`:

```rust
use colored::Colorize;

println!("{} {}", "ok".green().bold(), "warning".yellow());
println!("{}", "error".red().on_black().bold());
```

`Colorize` methods return `ColoredString`, enabling style composition via chaining.

## 2. Dynamic and truecolor APIs

`colored` supports named, bright, ANSI, and truecolor values.

```rust
use colored::{Colorize, CustomColor};

let accent = CustomColor::new(0, 120, 120);
println!("{}", "custom".custom_color(accent));
println!("{}", "bg".on_custom_color((0, 120, 120)));
println!("{}", "rgb".truecolor(0, 255, 136));
println!("{}", "hex".color("#0057B7").on_color("#fd0"));
```

Important implementation detail from upstream `src/color.rs`:
- truecolor rendering checks `COLORTERM` for `truecolor`/`24bit`
- when unsupported, truecolor is mapped to nearest 16-color ANSI equivalent

## 3. Global color-control behavior

Use control methods when you explicitly need to override environment behavior:

```rust
colored::control::set_override(true);   // always colorize
colored::control::set_override(false);  // never colorize
colored::control::unset_override();     // return to env-driven behavior
```

On Windows, `set_virtual_terminal(true)` enables VT processing for ANSI escapes.

## 4. Environment variable precedence

From upstream `control.rs` behavior:

1. `CLICOLOR_FORCE` (non-zero) => force color on
2. else `NO_COLOR` present => force color off
3. else `CLICOLOR` + tty check controls colorization
4. manual override via `set_override` takes top runtime precedence

This is useful for CLI flags like `--color auto|always|never`:
- `always` => `set_override(true)`
- `never` => `set_override(false)`
- `auto` => `unset_override()`

## 5. Style composition details

`Style` and `Styles` support bitwise composition for custom presets:

```rust
use colored::{Style, Styles};

let emphasis = Style::from(Styles::Bold) | Styles::Underline | Styles::Italic;
assert!(emphasis.contains(Styles::Bold));
```

Useful when centralizing semantic style maps (e.g., info/warn/error themes).

## 6. Practical integration guidance

- Keep colors semantic (success/info/warn/error), not decorative.
- For CI/non-interactive contexts, keep default behavior env-driven.
- Avoid hardcoding `set_override(true)` globally unless user opts in.
- If building table/structured output, apply color after formatting to avoid alignment surprises.

## 7. Source index

Primary upstream files used:
- `colored-rs/colored/README.md`
- `colored-rs/colored/examples/control.rs`
- `colored-rs/colored/examples/custom_colors.rs`
- `colored-rs/colored/src/lib.rs`
- `colored-rs/colored/src/control.rs`
- `colored-rs/colored/src/color.rs`
- `colored-rs/colored/src/style.rs`
