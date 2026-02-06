# Feature: Sandbox Termination (`asi terminate`)

```
worktree: asi-terminate
branch: asi-terminate
```

## Overview

Add a `terminate` subcommand to the ASI CLI that can terminate sandboxes by various
selectors: individual sandbox ID, individual sandbox name, all sandboxes for a project
directory, all sandboxes for a specific agent type, or all ASI sandboxes globally.

## Current Behavior

There is no `asi terminate` subcommand. The CLI has two subcommands: `create` and `exec`.

### Relevant SDK APIs (`crates/modal-rs/src/sandbox.rs`)

**Terminate a sandbox:**
```rust
// On the Sandbox struct (line 1187)
pub async fn terminate(&self, client: &mut ModalClient) -> Result<()>

// On SandboxService (line 1286)
pub async fn terminate(&mut self, sandbox: &Sandbox) -> Result<()>
```

**Look up by ID:**
```rust
pub async fn from_id(client: &mut ModalClient, sandbox_id: &str) -> Result<Sandbox>
```

**Look up by name:**
```rust
pub async fn from_name(
    client: &mut ModalClient,
    app_name: &str,
    name: &str,
    environment_name: Option<&str>,
) -> Result<Sandbox>
```

**List sandboxes:**
```rust
pub async fn list(&mut self, options: SandboxListOptions) -> Result<Vec<SandboxInfo>>
```

Where:
```rust
pub struct SandboxListOptions {
    pub app_id: Option<String>,
    pub environment_name: Option<String>,
    pub include_finished: bool,
    pub before_timestamp: Option<f64>,
    pub tags: Vec<SandboxTag>,
}

pub struct SandboxInfo {
    pub id: String,
    pub name: Option<String>,
    pub created_at: f64,
    pub task_info: Option<SandboxTaskInfo>,
    pub app_id: Option<String>,
    pub image_id: Option<String>,
    pub timeout_secs: Option<u32>,
    pub idle_timeout_secs: Option<u32>,
}
```

### Sandbox naming convention

Sandboxes are currently named `asi-{agent}-{index}` (e.g., `asi-codex-0`, `asi-claude-1`).

**Important:** There is a parallel task (`asi-create-naming-and-output.md`) that changes
the naming scheme to `asi-{project}-{agent}-{index}`. This terminate task should be
designed to work with **both** naming schemes. Filtering by project or agent should use
prefix/substring matching on sandbox names.

## Desired Behavior

```bash
# Terminate a single sandbox by ID
asi terminate sb-abc123

# Terminate a single sandbox by name
asi terminate --name asi-codex-0 --app asi

# Terminate all sandboxes for a project directory
asi terminate --project my-app --app asi

# Terminate all sandboxes for an agent type
asi terminate --agent codex --app asi
asi terminate --agent claude --app asi

# Terminate ALL ASI sandboxes
asi terminate --all --app asi
```

Each mode prints a summary of what was terminated to stderr:

```
Terminated 3 sandbox(es):
  asi-my-app-codex-0  (sb-abc123)
  asi-my-app-codex-1  (sb-def456)
  asi-my-app-claude-0 (sb-ghi789)
```

If no sandboxes match, print a message and exit 0:

```
No matching sandboxes found.
```

## Files to Change

### `crates/asi/src/cli.rs`

1. **Add `Terminate` variant** to the `Command` enum:

```rust
#[derive(Subcommand, Debug)]
pub enum Command {
    Create(CreateArgs),
    Exec(ExecArgs),
    /// Terminate running sandboxes.
    Terminate(TerminateArgs),
}
```

2. **Define `TerminateArgs`**:

```rust
#[derive(Args, Debug)]
pub struct TerminateArgs {
    /// Sandbox ID to terminate.
    #[arg(group = "selector")]
    pub sandbox_id: Option<String>,

    /// Sandbox name to terminate (requires --app).
    #[arg(long, group = "selector")]
    pub name: Option<String>,

    /// Terminate all sandboxes for this project directory name.
    #[arg(long, group = "selector")]
    pub project: Option<String>,

    /// Terminate all sandboxes for this agent type (codex or claude).
    #[arg(long, group = "selector", value_parser = ["codex", "claude"])]
    pub agent: Option<String>,

    /// Terminate ALL ASI sandboxes.
    #[arg(long, group = "selector")]
    pub all: bool,

    /// App name (required for --name, --project, --agent, --all).
    #[arg(long)]
    pub app: Option<String>,

    /// Modal environment.
    #[arg(long)]
    pub environment: Option<String>,
}
```

### `crates/asi/src/terminate.rs` (new file)

Core termination logic:

```rust
pub async fn run_terminate(args: TerminateArgs) -> anyhow::Result<()>
```

**Implementation:**

1. **Validate args**: Exactly one selector must be provided. `--app` is required for all
   selectors except bare sandbox ID.

2. **By sandbox ID** (`args.sandbox_id`):
   - `Sandbox::from_id(client, id)` then `sandbox.terminate(client)`.
   - Print terminated sandbox info.

3. **By name** (`args.name`):
   - `Sandbox::from_name(client, app, name, env)` then `sandbox.terminate(client)`.
   - Print terminated sandbox info.

4. **By project** (`args.project`):
   - List all sandboxes via `SandboxService::list`.
   - Filter by name prefix `asi-{project}-` (matching both old and new naming schemes).
   - Terminate each matching sandbox concurrently.
   - Print summary.

5. **By agent** (`args.agent`):
   - List all sandboxes via `SandboxService::list`.
   - Filter by name containing `-{agent}-` somewhere after the `asi-` prefix.
   - Terminate each matching sandbox concurrently.
   - Print summary.

6. **All** (`args.all`):
   - List all sandboxes via `SandboxService::list`.
   - Filter by name prefix `asi-`.
   - Terminate each matching sandbox concurrently.
   - Print summary.

**Concurrent termination:** Use `futures_util::future::join_all` to terminate in parallel.
Collect results and report both successes and failures.

### `crates/asi/src/lib.rs`

Add `pub mod terminate;`.

### `crates/asi/src/main.rs`

Add dispatch for the `Terminate` subcommand:

```rust
Command::Terminate(args) => {
    asi::terminate::run_terminate(args).await
}
```

### Determining the app ID for listing

`SandboxListOptions` requires `app_id` (the internal ID), not the app name. To convert:
- Use `client.get_or_create_app(app_name, environment, AppOptions::create_if_missing())`
  to get the `App` struct which has `.app_id`.
- Or check if there's a simpler lookup -- but `get_or_create_app` is already used in
  `run_create` and works fine.

Alternatively, `SandboxListOptions` can leave `app_id` empty and filter by environment only,
then post-filter by name prefix. This is simpler and avoids creating apps. **Prefer this
approach.**

## Tests

### Unit tests in `cli.rs`

- Parse `asi terminate sb-123` (by ID).
- Parse `asi terminate --name foo --app asi` (by name).
- Parse `asi terminate --project my-app --app asi` (by project).
- Parse `asi terminate --agent codex --app asi` (by agent).
- Parse `asi terminate --all --app asi` (all).
- Reject multiple selectors (e.g., `--all` and `--agent`).
- Reject `--agent invalid-value`.

### Unit tests in `terminate.rs`

- Validation: missing selector errors.
- Validation: `--name` without `--app` errors.
- Validation: `--project` without `--app` errors.
- Name filtering function: test against sandbox names matching both old (`asi-codex-0`) and
  new (`asi-my-app-codex-0`) naming schemes.

### Manual verification

```bash
cargo build -p asi --release

# Create some sandboxes
./target/release/asi create --codex 2

# Terminate by name
./target/release/asi terminate --name asi-codex-0 --app asi

# Terminate all
./target/release/asi terminate --all --app asi
```

## Quality Expectations

- Termination is idempotent: terminating an already-terminated sandbox should not error
  fatally (log a warning and continue).
- Concurrent termination for batch operations.
- All existing tests continue to pass.
- Run `cargo fmt --all`, `cargo clippy -p asi -- -D warnings`, `cargo test -p asi`,
  `cargo build -p asi --release`.
- Update `AGENTS.md` asi notes with new subcommand.
- Update `crates/asi/docs/README.md` with terminate examples.
