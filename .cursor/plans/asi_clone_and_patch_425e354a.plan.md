---
name: ASI Clone and Patch
overview: Implement a high-performance, non-blocking sandbox creation flow in the `asi` crate that detects local git state, creates the sandbox immediately (printing the ID), then spawns a background task that clones the repo inside the sandbox and applies local patches -- all using a single batched shell script to minimize gRPC round-trips.
todos:
  - id: detect-repo
    content: Implement `detect_repo_state()` -- local git inspection via `std::process::Command` (remote URL, branch, user config, dirty diff, ahead format-patch)
    status: completed
  - id: script-gen
    content: Implement `generate_setup_script()` and `generate_patch_script()` -- produce bash scripts as strings
    status: completed
  - id: setup-repo
    content: Implement `setup_sandbox_repo()` -- write scripts + patches via SandboxFilesystem, exec setup.sh (with optional github secret), exec apply-patches.sh
    status: completed
  - id: upload-fallback
    content: Implement `upload_cwd_to_sandbox()` -- non-git fallback using `ignore` crate walk + SandboxFilesystem writes
    status: completed
  - id: rewrite-main
    content: Rewrite `main()` -- detect state, create sandbox, print ID, tokio::spawn background setup, await handle
    status: completed
  - id: cleanup
    content: "Remove dead code: AUTH_SCRIPT, SandboxKind enum, create_workdir_volume, per-agent sandbox fns. Keep login_from_local_codex_auth as optional hook"
    status: completed
  - id: build-test
    content: Run cargo fmt, clippy, build, test to validate
    status: completed
isProject: false
---

# ASI: Non-blocking Sandbox with Git Clone + Patch

## Architecture

```mermaid
sequenceDiagram
    participant Local as Local Machine
    participant API as Modal API
    participant SB as Sandbox Container

    rect rgb(40,40,40)
    Note over Local: Phase 1 - Local Detection (under 200ms)
    Local->>Local: detect_repo_state()
    Local->>Local: git diff HEAD -> dirty_patch
    Local->>Local: git format-patch @{upstream}..HEAD -> ahead_patches
    end

    rect rgb(40,40,40)
    Note over Local,API: Phase 2 - Create Sandbox (2-5s, blocking)
    Local->>API: sandboxes().create()
    API-->>Local: Sandbox ID
    Local->>Local: println!(sandbox_id) -- USER UNBLOCKED
    end

    rect rgb(40,40,40)
    Note over Local,SB: Phase 3 - Background Setup (tokio::spawn)
    Local->>SB: filesystem().open("/tmp/setup.sh") + write script
    Local->>SB: filesystem() write patch files (if any)
    Local->>SB: exec ["bash", "/tmp/setup.sh"] -- single round-trip
    Note over SB: script does: git config + git clone
    Local->>SB: exec ["bash", "/tmp/apply-patches.sh"] (if patches)
    Note over SB: script does: git am + git apply
    Local-->>Local: eprintln!("sandbox ready")
    end
```



## Files to modify

- [crates/asi/src/main.rs](crates/asi/src/main.rs) -- rewrite with new flow
- [crates/asi/Cargo.toml](crates/asi/Cargo.toml) -- no new deps needed (already has `tokio`, `futures-util`, `anyhow`)

## Detailed design

### 1. Local git state detection

New struct and function at the top of `main.rs`:

```rust
struct LocalRepoState {
    remote_url: String,             // from `git remote get-url origin`
    branch: String,                 // from `git branch --show-current`
    user_name: String,              // from `git config user.name` or fallback
    user_email: String,             // from `git config user.email` or fallback
    dirty_patch: Option<Vec<u8>>,   // `git diff HEAD` (uncommitted changes)
    ahead_patches: Vec<Vec<u8>>,    // `git format-patch --stdout @{upstream}..HEAD`
}

fn detect_repo_state(cwd: &Path) -> Option<LocalRepoState>
```

Implementation:

- Run `git rev-parse --is-inside-work-tree` to confirm git repo
- Run `git remote get-url origin` to get remote URL
- Run `git branch --show-current` for branch name
- Run `git config user.name` / `git config user.email` with env var fallbacks (same chain as `modalrs`: `GIT_AUTHOR_NAME` -> `GIT_COMMITTER_NAME` -> `USER` -> `"asi"`)
- Run `git rev-list --count @{upstream}..HEAD` to check if ahead; if >0, run `git format-patch --stdout @{upstream}..HEAD` to produce a single mbox-format byte stream
- Run `git diff HEAD` to check for uncommitted changes; if non-empty, capture as `dirty_patch`
- All commands use `std::process::Command` (synchronous is fine, these are fast local operations)

### 2. Setup script generation

New function:

```rust
fn generate_setup_script(repo: &LocalRepoState, workdir: &str, has_github_token: bool) -> String
```

Produces a single bash script that does ALL of the following in one exec call (vs. 5-7 separate execs in `modalrs`):

```bash
#!/bin/bash
set -euo pipefail
git config --global user.name "..."
git config --global user.email "..."
git config --global safe.directory "*"
# Only if GITHUB_TOKEN is available:
git config --global credential.https://github.com.helper \
  '!f() { echo username=x-access-token; echo "password=$GITHUB_TOKEN"; }; f'
git config --global url.https://github.com/.insteadOf git@github.com:
git config --global url.https://github.com/.insteadOf ssh://git@github.com/
# Clone
git clone --single-branch --branch "$BRANCH" "$REMOTE_URL" "$WORKDIR"
```

This collapses what `modalrs` does in 15-21 gRPC round-trips into a single exec.

### 3. Patch application script

New function:

```rust
fn generate_patch_script(
    workdir: &str,
    has_ahead: bool,
    has_dirty: bool,
) -> String
```

Produces:

```bash
#!/bin/bash
set -euo pipefail
cd /workdir
# Apply unpushed commits (if any)
if [ -f /tmp/ahead.patch ]; then
    git am /tmp/ahead.patch
fi
# Apply uncommitted changes (if any)
if [ -f /tmp/dirty.patch ]; then
    git apply /tmp/dirty.patch
fi
```

### 4. Background setup task

New async function:

```rust
async fn setup_sandbox_repo(
    mut client: ModalClient,
    sandbox: Sandbox,
    repo: LocalRepoState,
    workdir: String,
    github_secret: Option<Secret>,
) -> anyhow::Result<()>
```

Steps:

1. Get a `SandboxFilesystem` handle (one `sandbox_task_id` RPC)
2. Write `/tmp/setup.sh` via filesystem API (open + write + flush + close = 4 RPCs)
3. If `ahead_patches` is non-empty, write `/tmp/ahead.patch` (4 RPCs)
4. If `dirty_patch` is non-empty, write `/tmp/dirty.patch` (4 RPCs)
5. `sandbox.exec()` with `["bash", "/tmp/setup.sh"]` -- single exec does all git config + clone. If `github_secret` is present, attach it via `SandboxExecOptions::with_secrets()` so `$GITHUB_TOKEN` is available to the credential helper during clone
6. If patches exist, `sandbox.exec()` with `["bash", "/tmp/apply-patches.sh"]` with workdir set

**Total worst case (ahead + dirty): ~17 RPCs** vs. `modalrs`'s ~2000+ for a 500-file repo.

### 5. Non-git CWD fallback

When `detect_repo_state()` returns `None`, fall back to the existing `modalrs`-style filesystem upload. This reuses the pattern already proven in `modalrs` -- collect files with `ignore` crate (respecting `.gitignore`), upload via `SandboxFilesystem`. This path is slower but correct for non-git directories.

New function:

```rust
async fn upload_cwd_to_sandbox(
    mut client: ModalClient,
    sandbox: Sandbox,
    cwd: PathBuf,
    workdir: String,
) -> anyhow::Result<()>
```

This uses the `ignore` crate (already in `Cargo.toml`) and `path-slash` (already in `Cargo.toml`) to walk and upload.

### 6. Revised `main()` flow

```rust
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _guard = enable_output();
    let cwd = std::env::current_dir()?;
    let repo_state = detect_repo_state(&cwd);

    let mut client = ModalClient::connect().await?;
    let app = client
        .get_or_create_app("asi", "main", AppOptions::create_if_missing())
        .await?;
    let image = client.images().from_id("im-eIJSk0lJj0HdrByLQOU2Jc").await?;

    // Resolve GitHub secret (optional, non-fatal if missing)
    let github_secret = client
        .secrets()
        .from_name("github", &app.environment, SecretFromNameOptions {
            required_keys: vec!["GITHUB_TOKEN".into()],
        })
        .await
        .ok();

    let sandbox_options = SandboxOptions::default()
        .with_encrypted_ports(vec![8080])
        .with_timeout(86400)
        .with_idle_timeout(86400)
        .with_workdir("/workdir");

    let sandbox = client
        .sandboxes()
        .create(&app, &image, sandbox_options)
        .await?;

    // User is unblocked here
    println!("{}", sandbox.id());

    // Background setup
    let setup_client = client.clone();
    let setup_sandbox = sandbox.clone();
    let workdir = "/workdir".to_string();
    let setup_handle = tokio::spawn(async move {
        let result = if let Some(repo) = repo_state {
            setup_sandbox_repo(
                setup_client, setup_sandbox, repo, workdir, github_secret,
            ).await
        } else {
            upload_cwd_to_sandbox(
                setup_client, setup_sandbox, cwd, workdir,
            ).await
        };
        if let Err(e) = &result {
            eprintln!("Warning: background setup failed: {e}");
        }
        result
    });

    // Wait for background setup before exiting
    setup_handle.await??;

    Ok(())
}
```

Note: We `await` the `setup_handle` at the end so the process doesn't exit before setup completes. The key point is that the sandbox ID is printed immediately -- if `asi` is called programmatically, the caller gets the ID right away and can start polling/using the sandbox. The setup completes in the background.

### 7. What we remove

- `create_workdir_volume` -- no more per-sandbox ephemeral volumes (clone replaces upload)
- `create_claude_code_sandbox` / `create_codex_sandbox` / `SandboxKind` -- simplify to a single flow for now (agent-specific auth like codex `auth.json` can be added back as a post-setup hook later)
- `create_many_sandboxes` -- keep but adapt; each sandbox gets its own `tokio::spawn` for setup
- `AUTH_SCRIPT` / `login_from_local_codex_auth` -- keep `login_from_local_codex_auth` as an optional post-setup step, remove the dead `AUTH_SCRIPT` constant

### 8. Error handling

- `detect_repo_state` returns `None` on any git command failure (graceful fallback to CWD upload)
- Background setup failures are logged to stderr but don't crash the process
- If clone fails (e.g., private repo without credentials), the error is reported clearly
- If patch application fails (e.g., conflict), the repo is left at the clean clone state with a warning

### 9. Performance comparison


| Operation                     | `modalrs`                      | `asi` (this plan)                       |
| ----------------------------- | ------------------------------ | --------------------------------------- |
| Git config                    | 5-7 exec calls, 15-21 RPCs     | 1 exec call, ~3 RPCs                    |
| Code delivery (500-file repo) | Upload all files, ~2000 RPCs   | `git clone` inside sandbox, 1 exec call |
| Patch (3 commits + dirty)     | N/A (uploads everything)       | Write 2 files + 1 exec, ~9 RPCs         |
| User sees sandbox ID          | After upload + setup completes | Immediately after create (~3s)          |
| **Total RPCs (worst case)**   | **~2030**                      | **~17**                                 |


