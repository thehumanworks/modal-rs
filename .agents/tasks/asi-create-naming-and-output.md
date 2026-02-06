# Feature: Improved Sandbox Naming, Conflict-Free Indexing, and Rich Creation Output

```
worktree: asi-create-naming
branch: asi-create-naming
```

## Overview

Sandbox names created by `asi create` are currently simple (`asi-codex-0`, `asi-claude-1`).
They do not reflect which project directory they were created from, making it impossible to
distinguish sandboxes across projects. Additionally, the index always starts at 0 with no
awareness of existing sandboxes, risking name collisions. The creation output is also bare --
just sandbox IDs with no context.

This task makes sandbox naming project-aware and conflict-free, and replaces the plain ID
list with a rich summary table.

## Current Behavior

### Sandbox naming (`crates/asi/src/sandbox.rs`)

```rust
// create_many_sandboxes (line 232)
let name = format!("asi-{}-{}", kind.label(), i);
```

Names are `asi-codex-0`, `asi-claude-1`, etc. The index `i` is always 0-based from the batch
count, with no check for existing sandboxes.

### Volume naming (`crates/asi/src/sandbox.rs`)

```rust
// create_workdir_volume (line 72)
let workdir_volume_name = format!("asi-{}-{}-{}", agent_harness, cwd_str, Uuid::new_v4());
```

Volumes already include `cwd_str` (lowercased last component of CWD) and a UUID, so they
are naturally unique.

### Creation output (`crates/asi/src/main.rs`)

```rust
// run_create (lines 63-66)
for sb in &sandboxes {
    println!("{}", sb.id());
}
```

Prints only sandbox IDs, one per line. No project, agent type, volume, or expiry info.

## Desired Behavior

### 1. Project-aware sandbox naming

Sandbox names should include the project directory name (matching volume convention):

```
asi-{project}-{agent}-{index}
```

Example: in a directory named `my-app`, creating 2 codex sandboxes produces:
`asi-my-app-codex-0`, `asi-my-app-codex-1`.

The `project` component is derived the same way volumes do it: lowercased last component
of CWD. It must be sanitized to match Modal's sandbox naming rules
(`^[a-zA-Z0-9-_.]+$`, max 64 chars).

### 2. Conflict-free indexing

Before creating sandboxes, list existing active sandboxes (using `SandboxService::list`)
and determine the highest existing index for each `(project, agent)` pair. New sandboxes
start at `max_existing_index + 1`.

Example: if `asi-my-app-codex-0` and `asi-my-app-codex-1` already exist and the user
requests 2 more codex sandboxes, the new ones are named `asi-my-app-codex-2` and
`asi-my-app-codex-3`.

### 3. Rich creation output

After creation, print a table to stderr with columns:

```
PROJECT    AGENT    NAME                   SANDBOX ID       VOLUME                                    EXPIRES
my-app     codex    asi-my-app-codex-2     sb-abc123def     asi-codex-my-app-<uuid>                   2026-02-07 13:05 PST
my-app     claude   asi-my-app-claude-0    sb-xyz789ghi     asi-claude-my-app-<uuid>                  2026-02-07 13:05 PST
```

- PROJECT: lowercased CWD directory name
- AGENT: `codex` or `claude`
- NAME: the sandbox name
- SANDBOX ID: the sandbox ID returned by Modal
- VOLUME: the workdir volume name
- EXPIRES: `now + timeout` in local datetime (the timeout defaults to 86400s = 24h)

Continue printing sandbox IDs to stdout (one per line) for machine consumption.

## Files to Change

### `crates/asi/src/sandbox.rs`

1. **Extract project name computation** into a reusable function
   `fn project_slug() -> anyhow::Result<String>` that returns the lowercased, sanitized
   last component of CWD.

2. **Add index discovery**: new function
   `async fn next_sandbox_index(client, app, project, agent_label) -> anyhow::Result<usize>`
   that calls `client.sandboxes().list(SandboxListOptions { ... })`, filters sandbox names
   matching `asi-{project}-{agent_label}-`, parses the numeric suffix, and returns
   `max + 1` (or 0 if none exist).

3. **Update `create_many_sandboxes`**:
   - Accept `project: &str` parameter.
   - Call `next_sandbox_index` for each agent type before spawning creation futures.
   - Use `format!("asi-{}-{}-{}", project, kind.label(), start_index + i)` for names.
   - Return a richer result type (e.g., `Vec<SandboxCreationResult>`) that includes
     the sandbox, its name, the volume name, and the agent kind.

4. **Update `create_workdir_volume`**: Return the volume name alongside the Volume object
   so it can be included in the output.

5. **Create a struct**:
   ```rust
   pub struct SandboxCreationResult {
       pub sandbox: Sandbox,
       pub name: String,
       pub kind: SandboxKind,
       pub volume_name: String,
   }
   ```

### `crates/asi/src/main.rs`

1. **Update `run_create`**: Compute `project_slug()` once, pass to `create_many_sandboxes`.
2. **Replace plain ID output**: After creation, print sandbox IDs to stdout (unchanged for
   machine use), then print the rich table to stderr.
3. **Compute expiry**: `chrono::Local::now() + chrono::Duration::seconds(resolved.timeout)`
   formatted as `%Y-%m-%d %H:%M %Z`.

### `crates/asi/Cargo.toml`

Add `chrono` dependency for local datetime formatting.

## SDK APIs Used

- `SandboxService::list(SandboxListOptions)` -- list existing sandboxes to find indices.
  Available in the modal-rs SDK at `crates/modal-rs/src/sandbox.rs`.
  `SandboxListOptions` has `app_id`, `environment_name`, `include_finished`, `tags`.
  Returns `Vec<SandboxInfo>` where `SandboxInfo` has `id`, `name: Option<String>`,
  `created_at`, `task_info`, etc.

## Tests

### Unit tests in `sandbox.rs`

- `project_slug()` returns correct lowercased string for various CWD values.
- Sanitization strips invalid characters.
- Index parsing from sandbox names: verify `next_sandbox_index` logic with mock name lists
  (test the parsing function separately from the API call).
- Name generation with non-zero start index.

### Unit tests in `main.rs` or a helper module

- Expiry formatting produces expected local datetime string.

## Quality Expectations

- Sandbox IDs on stdout remain one-per-line for piping.
- stderr table is human-readable but not required to be machine-parseable.
- All existing CLI tests continue to pass.
- Run `cargo fmt --all`, `cargo clippy -p asi -- -D warnings`, `cargo test -p asi`,
  `cargo build -p asi --release`.
- Update `AGENTS.md` asi notes with the new naming scheme.
- Update `crates/asi/docs/README.md` with new output format.
