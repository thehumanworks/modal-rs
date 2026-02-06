# Feature: Optional Ports, Env Vars, and Secrets on `asi create`

```
worktree: asi-create-options
branch: asi-create-options
```

## Overview

Add optional CLI flags to `asi create` for specifying additional encrypted/unencrypted ports,
environment variables, and Modal secrets (by name). These must not override existing
per-agent defaults -- they are additive.

## Current Behavior

### Hardcoded defaults in `crates/asi/src/sandbox.rs`

Both `create_claude_code_sandbox` and `create_codex_sandbox` hardcode ports and secrets:

```rust
// Claude Code sandbox (lines 129-141)
let sandbox_options = SandboxOptions::default()
    .with_name(name)
    .with_unencrypted_ports(vec![22])
    .with_encrypted_ports(vec![3000, 4093, 5173, 8000, 8080, 8081])
    .with_env(HashMap::from_iter([("IS_SANDBOX".to_string(), "1".to_string())]))
    .with_secrets(vec![claude_code_secret, github_secret])
    // ...

// Codex sandbox (lines 183-191)
let sandbox_options = SandboxOptions::default()
    .with_name(name)
    .with_unencrypted_ports(vec![22])
    .with_encrypted_ports(vec![3000, 4093, 5173, 8000, 8080, 8081])
    .with_secrets(vec![github_secret])
    // ...
```

There is no way to add extra ports, env vars, or secrets from the CLI.

### CLI (`crates/asi/src/cli.rs`)

`CreateArgs` has no flags for ports, env, or secrets.

### Config (`crates/asi/src/config.rs`)

`SandboxConfig` and `ResolvedConfig` have no fields for ports, env, or secrets.

## Desired Behavior

### New CLI flags on `CreateArgs`

```
--port <PORT>              Additional encrypted port (repeatable)
--port-plain <PORT>        Additional unencrypted port (repeatable)
--env <KEY=VALUE>          Additional environment variable (repeatable)
--secret <NAME>            Additional Modal secret by name (repeatable)
```

All flags are optional and repeatable. They are **additive** to per-agent defaults:
- Extra ports are merged (deduplicated) with the hardcoded default ports.
- Extra env vars are merged with agent defaults. If there is a conflict (e.g., user passes
  `--env IS_SANDBOX=0` but Claude default sets `IS_SANDBOX=1`), the **agent default wins**
  to prevent breaking agent-specific requirements.
- Extra secrets are appended to the agent's default secret list.

### Config file support

Add optional fields to `SandboxConfig` in `config.toml`:

```toml
[sandbox]
encrypted_ports = [9090]
unencrypted_ports = [8443]
env = { MY_VAR = "value" }
secrets = ["my-secret"]
```

CLI flags take precedence over config file values (both are additive to hardcoded defaults).

### Merge order

```
hardcoded agent defaults + config file extras + CLI flag extras
```

For env vars specifically: agent defaults > config extras > CLI extras (agent wins conflicts).

## Files to Change

### `crates/asi/src/cli.rs`

Add to `CreateArgs`:

```rust
/// Additional encrypted ports to open (repeatable).
#[arg(long = "port", value_name = "PORT")]
pub encrypted_ports: Vec<u32>,

/// Additional unencrypted ports to open (repeatable).
#[arg(long = "port-plain", value_name = "PORT")]
pub unencrypted_ports: Vec<u32>,

/// Additional environment variables as KEY=VALUE (repeatable).
#[arg(long = "env", value_name = "KEY=VALUE")]
pub extra_env: Vec<String>,

/// Additional Modal secrets by name (repeatable).
#[arg(long = "secret", value_name = "NAME")]
pub extra_secrets: Vec<String>,
```

### `crates/asi/src/config.rs`

Add to `SandboxConfig`:

```rust
pub encrypted_ports: Option<Vec<u32>>,
pub unencrypted_ports: Option<Vec<u32>>,
pub env: Option<HashMap<String, String>>,
pub secrets: Option<Vec<String>>,
```

Add to `ResolvedConfig`:

```rust
pub extra_encrypted_ports: Vec<u32>,
pub extra_unencrypted_ports: Vec<u32>,
pub extra_env: HashMap<String, String>,
pub extra_secrets: Vec<String>,
```

In `ResolvedConfig::from_cli_and_config`:
- Merge CLI `encrypted_ports` with config `encrypted_ports` (deduplicate).
- Merge CLI `unencrypted_ports` with config `unencrypted_ports` (deduplicate).
- Parse CLI `extra_env` (split on first `=`), merge with config `env`.
- Merge CLI `extra_secrets` with config `secrets` (deduplicate).

### `crates/asi/src/sandbox.rs`

Update `create_claude_code_sandbox` and `create_codex_sandbox`:

1. **Ports**: Merge `resolved.extra_encrypted_ports` into the default `vec![3000, ...]`
   and `resolved.extra_unencrypted_ports` into `vec![22]`. Deduplicate.

2. **Env vars**: Start with `resolved.extra_env`, then overwrite with agent defaults
   (so agent defaults always win). For Claude: `IS_SANDBOX=1` always set.

3. **Secrets**: Resolve extra secrets by name using the `modal_secret!` macro, append
   to the agent's default secrets list.

The function signatures will need to accept `&ResolvedConfig` (they already do), so no
signature changes are needed -- just read the new fields from `resolved`.

## SDK APIs Used

- `SandboxOptions::with_encrypted_ports(Vec<u32>)` -- already used, takes final merged list.
- `SandboxOptions::with_unencrypted_ports(Vec<u32>)` -- already used.
- `SandboxOptions::with_env(HashMap<String, String>)` -- already used.
- `SandboxOptions::with_secrets(Vec<Secret>)` -- already used.
- `SecretService::from_name(name, env, opts)` via the `modal_secret!` macro -- for
  resolving extra secret names to Secret objects.

## Tests

### Unit tests in `cli.rs`

- Parse `--port 9090 --port 9091 --port-plain 8443`.
- Parse `--env FOO=bar --env BAZ=qux`.
- Parse `--secret my-secret --secret another`.
- Parse `--env KEY=VALUE=WITH=EQUALS` (value contains `=`).

### Unit tests in `config.rs`

- `ResolvedConfig` correctly merges CLI + config ports (deduplication).
- `ResolvedConfig` correctly merges CLI + config env vars.
- `ResolvedConfig` correctly merges CLI + config secrets (deduplication).

### Unit tests in `sandbox.rs`

- Port merge with defaults produces correct deduplicated list.
- Env merge: agent default wins over extra env on conflict.
- Env merge: non-conflicting extras are included.

## Quality Expectations

- Existing sandboxes with no extra flags behave identically (backward compatible).
- All existing tests continue to pass.
- Run `cargo fmt --all`, `cargo clippy -p asi -- -D warnings`, `cargo test -p asi`,
  `cargo build -p asi --release`.
- Update `AGENTS.md` asi notes with new CLI flags.
- Update `crates/asi/docs/README.md` with new flag examples.
