# clap Deep Reference

## TOC

1. Derive-first command modeling
2. Builder API for dynamic command trees
3. Argument relations and groups
4. Typed parsing and validation
5. Environment variable integration
6. Completion generation
7. Practical integration guidance
8. Source index

## 1. Derive-first command modeling

Use derive APIs for most stable CLIs:

```rust
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(version, about, long_about = None)]
#[command(propagate_version = true)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Add { name: Option<String> },
}
```

Why: lower boilerplate, type-safe dispatch, direct help/docs from attributes.

## 2. Builder API for dynamic command trees

Use builder API when command definitions are runtime-composed:

```rust
use clap::{arg, command, value_parser, ArgAction, Command};
use std::path::PathBuf;

let matches = command!()
    .arg(arg!([name] "Optional name"))
    .arg(
        arg!(-c --config <FILE>)
            .required(false)
            .value_parser(value_parser!(PathBuf)),
    )
    .arg(arg!(-d --debug ...).action(ArgAction::Count))
    .subcommand(
        Command::new("test")
            .arg(arg!(-l --list).action(ArgAction::SetTrue)),
    )
    .get_matches();
```

## 3. Argument relations and groups

Express relations in parser declarations (not ad-hoc logic):

### Derive relations + flatten + group

```rust
#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    vers: Vers,

    #[arg(group = "input")]
    input_file: Option<String>,

    #[arg(long, group = "input")]
    spec_in: Option<String>,

    #[arg(short, requires = "input")]
    config: Option<String>,
}

#[derive(clap::Args)]
#[group(required = true, multiple = false)]
struct Vers {
    #[arg(long)] major: bool,
    #[arg(long)] minor: bool,
    #[arg(long)] patch: bool,
}
```

### Builder relations

```rust
.group(
    ArgGroup::new("vers")
        .required(true)
        .args(["set-ver", "major", "minor", "patch"]),
)
.arg(arg!(config: -c <CONFIG>).requires("input"))
```

## 4. Typed parsing and validation

### Range constraints with typed parsers

```rust
#[derive(Parser)]
struct Cli {
    #[arg(value_parser = clap::value_parser!(u16).range(1..))]
    port: u16,
}
```

### `ValueEnum` for constrained options

```rust
#[derive(clap::ValueEnum, Copy, Clone)]
enum Mode { Fast, Slow }

#[derive(Parser)]
struct Cli {
    #[arg(value_enum)]
    mode: Mode,
}
```

### Flag counting

```rust
#[derive(Parser)]
struct Cli {
    #[arg(short, long, action = clap::ArgAction::Count)]
    verbose: u8,
}
```

### Custom parser function

```rust
#[arg(short = 'D', value_name = "KEY=VALUE", value_parser = parse_key_val::<String, i32>)]
defines: Vec<(String, i32)>;
```

### `TypedValueParser` for advanced behavior

Use when you need custom parse + completion/possible-values behavior in one parser.
Pattern from `examples/typed-derive/custom.rs`: implement `ValueParserFactory` and `TypedValueParser` for your domain type.

## 5. Environment variable integration

Builder API supports env fallback:

```rust
arg!([arg] "some opt")
    .env("CLP_TEST_ENV")
    .action(clap::ArgAction::Set)
```

Observed behavior from upstream tests:
- env values register as `ValueSource::EnvVariable`
- command-line values override env values
- bool env flags can use `FalseyValueParser`

Derive API supports env mapping and naming strategy:

```rust
#[derive(Parser)]
#[command(rename_all_env = "kebab")]
struct BehaviorModel {
    #[arg(env)]
    be_nice: String,
}
```

And per-field overrides:

```rust
#[arg(rename_all_env = "pascal", env)]
be_aggressive: String,
```

## 6. Completion generation

Use `clap_complete` for shell completion files:

```rust
use clap_complete::{generate, Generator, Shell};

fn print_completions<G: Generator>(generator: G, cmd: &mut clap::Command) {
    generate(generator, cmd, cmd.get_name().to_string(), &mut std::io::stdout());
}
```

Build-time or runtime generation both work depending on distribution strategy.

## 7. Practical integration guidance

- Prefer derive API until you hit runtime command-generation requirements.
- Keep parser structs near entrypoint and pass typed config into business logic.
- Use `ArgAction::Count` for verbosity levels (`-v`, `-vv`, ...).
- Use `ValueEnum` and typed fields to avoid stringly-typed post-processing.
- Use relation attributes (`requires`, groups) to push validation into parser.

## 8. Source index

Primary upstream files used:
- `clap-rs/clap/examples/tutorial_derive/03_04_subcommands.rs`
- `clap-rs/clap/examples/tutorial_derive/04_03_relations.rs`
- `clap-rs/clap/examples/tutorial_builder/04_03_relations.rs`
- `clap-rs/clap/examples/tutorial_builder/01_quick.rs`
- `clap-rs/clap/examples/tutorial_derive/04_01_enum.rs`
- `clap-rs/clap/examples/tutorial_derive/04_02_parse.rs`
- `clap-rs/clap/examples/tutorial_derive/03_01_flag_count.rs`
- `clap-rs/clap/examples/typed-derive/custom.rs`
- `clap-rs/clap/examples/typed-derive/fn_parser.rs`
- `clap-rs/clap/examples/typed-derive/implicit.rs`
- `clap-rs/clap/examples/git-derive.rs`
- `clap-rs/clap/clap_complete/examples/completion.rs`
- `clap-rs/clap/tests/builder/env.rs`
- `clap-rs/clap/tests/derive/rename_all_env.rs`
