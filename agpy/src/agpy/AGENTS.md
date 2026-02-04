# The Agent Sandbox CLI

## Target File
- `./app.py`

## Expected CLI calling patterns
- `agi codex up -n {{NUMBER_OF_SANDBOXES}}` - creates a new sandbox (or `n` sandboxes), sets up git, copies cwd to the sandbox /workdir...
- `agi codex exec --sandbox-id {{SANDBOX_ID}} --model {{MODEL}} --reasoning-effort {{REASONING_EFFORT}} --resume {{SESSION_ID_OR_LAST}} -p|--prompt {{PROMPT}}` - executes a codex sandbox with the given model, reasoning effort, and resume option ("--last" or a session_id if set. Otherwise null, starting a new session).
- `agi codex down {{SANDBOX_ID}}` - terminates a sandbox
- `agi codex down --all` - terminates all running sandboxes
- `agi codex pull {{SANDBOX_ID}} --path [PATH]` - pulls a file or directory from a sandbox to the local filesystem. Defaults to full sandbox recursion otherwise.
- `agi codex pull --all --path [PATH]` - pulls all files and directories from all running sandboxes to the local filesystem. Defaults to full sandbox recursion otherwise.
- `agi codex cp {{SANDBOX_ID}} --local-path [LOCAL_PATH] --remote-path [REMOTE_PATH]` - copies a file or directory from the local filesystem to a sandbox. Defaults to full sandbox recursion when copying a directory. Behavior can be disabled via flag --no-recursion.
- `agi codex tunnel {{SANDBOX_ID}}` - opens a SSH tunnel to a sandbox. Defaults to copying the local SSH pub key id_ed25519.pub to the sandbox. The user can provide additional ssh pub key paths via `--pubkey-path` (repeatable).

Where SANDBOX_ID is being used in the commands above, it should also be possible to use the sandbox name instead (--sandbox-name) as an alternative.

## Features
- creating a sandbox defaults to NOT copying `cwd` (can be enabled via `--copy-cwd` flag)
- `--git-clone <repo>` clones a remote repository to /workdir. Accepts:
  - Shorthand: `owner/repo` (uses `gh repo clone` with your GitHub auth)
  - Full URL: `https://github.com/owner/repo.git` or `git@github.com:owner/repo.git`
- `--git-base-branch <branch>` checkouts the specified base branch (e.g., main, develop)
  - If not specified, uses the repo's default branch
- `--git-feature-branch <branch>` creates a new feature branch from the base branch
  - This is where you'll do your work
  - If not specified, stays on the base branch
- `--copy-cwd` copies the current directory to /workdir, respecting .gitignore but including .git
- `--copy-cwd` and `--git-clone` are mutually exclusive
- creating a sandbox sets up git for the sandbox including the user config (email and name)
- creating a sandbox can be done in parallel
- multi threading is used to leverage the speed of python 3.14 free threading build
- sandboxes can be ssh'ed into. On request for a sandbox SSH connection info is printed to stdout.

## Notes (Modal Python SDK)
- `modal.Sandbox.from_name(app_name, name)` resolves sandboxes by name inside an app.
- `modal.Sandbox.list(app_id=app.app_id)` yields running sandboxes for bulk operations (`--all`).
- File sync uses `Sandbox.mkdir`, `Sandbox.open`, and `Sandbox.ls` (ContainerFilesystemExec behind the scenes).
- `Sandbox.tunnels()` returns a port→Tunnel mapping; use `unencrypted_host/unencrypted_port` for SSH (port 22).
- For SSH tunnels, ensure `/run/sshd` exists and run `ssh-keygen -A` before starting `sshd`; starting with `-D` will block `Sandbox.exec`, so use daemon mode (no `-D`) or background it.
- `SendEnv` uses the local environment; allow it server-side with `AcceptEnv` (via `sshd -o` or config) and emit one `-o SendEnv=KEY` per key (don't comma-join).
- When writing `authorized_keys`, expand `~` in pubkey paths, split multi-key files by newline, de-duplicate, and end with a trailing newline.
- Local sandbox name aliases are stored at `~/.agi/sandboxes.json` to support `--sandbox-name`.
- When copying local files to a sandbox, always compute relative POSIX paths from the local root and join them to the remote base path; joining a remote base with an absolute local path drops the remote prefix.
- Gitignore filtering should be rooted at the local copy base (not `cwd`), include `.git` explicitly, and prune ignored directories during traversal to avoid needless work.

## Notes (Fire CLI)
- CLI entrypoints in `cli.py`, `image.py`, and `dockerfile_generator.py` now use `agi.fire_utils.Fire` instead of `fire.Fire`.
- `agi.fire_utils` normalizes kebab-case flags (e.g. `--continue-last`) to snake_case, expands unique single-letter short flags (e.g. `-c`), and treats boolean flags without explicit values as `True` (or `--no-<flag>` as `False`) even when followed by positional args.
