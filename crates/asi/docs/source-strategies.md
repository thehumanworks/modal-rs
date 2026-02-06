# Source Strategies

The source strategy controls how code from your local machine reaches the sandbox. Set it via
`--source <STRATEGY>` or `source = "..."` in the config file.

## `git-clone` (default)

Clones the repository from its remote origin inside the sandbox, then optionally applies local
changes on top. This is the fastest strategy for large repositories because it avoids uploading
files -- git runs inside the container.

### How it works

1. **Local detection** (`detect_repo_state`): runs local git commands to capture:
   - Remote URL (`git remote get-url origin`)
   - Current branch (`git branch --show-current`)
   - User name and email (git config, env var fallbacks)
   - Dirty patch: `git diff HEAD` (uncommitted staged + unstaged changes)
   - Ahead patches: `git format-patch --stdout @{upstream}..HEAD` (unpushed commits)

2. **Script generation**: produces two bash scripts as strings:
   - `setup.sh`: configures git identity, optional GitHub credential helper, and runs
     `git clone --single-branch`.
   - `apply-patches.sh`: applies `ahead.patch` via `git am` and `dirty.patch` via `git apply`.

3. **Remote execution**: writes scripts and patch files to `/tmp/` via the sandbox filesystem
   API, then executes them with `sandbox.exec()`. The entire git config + clone happens in a
   single exec call.

### `include_local_changes`

When `true` (default), both uncommitted changes and unpushed commits are captured and applied
after cloning. When `false` (or `--no-local-changes`), the sandbox gets a clean clone of the
upstream branch with no local modifications.

### GitHub private repos

The `"github"` Modal secret (`GITHUB_TOKEN`) is injected at sandbox creation time as a
sandbox-level secret, so `$GITHUB_TOKEN` is available in the environment for all commands.
The setup script configures a git credential helper that uses the token for HTTPS cloning,
and rewrites `git@github.com:` / `ssh://git@github.com/` URLs to HTTPS. No separate
per-exec secret injection is needed.

### Fallback

If the current directory is not a git repo (or remote/branch cannot be determined),
`git-clone` automatically falls back to `upload-cwd` with a warning on stderr.

## `upload-cwd`

Walks the current working directory using the `ignore` crate (respects `.gitignore` rules) and
uploads every file into the sandbox via the filesystem API.

This is useful for:
- Non-git directories
- Cases where you want an exact copy of local files without going through git

This strategy is slower than `git-clone` for large repos because every file is transferred
individually over gRPC.

## `none`

Skips code delivery entirely. Sandboxes are created empty (with only the workdir volume
mounted). Useful when:
- You plan to push code into the sandbox later via another mechanism
- You only need the sandbox environment (image, secrets, ports) without local code
