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
- `agi codex tunnel {{SANDBOX_ID}}` - opens a SSH tunnel to a sandbox. Defaults to copying the local SSH pub key id_ed25519.pub to the sandbox. The user can provide additional ssh pub key paths via `--pubkey-path` (repeatable).

Where SANDBOX_ID is being used in the commands above, it should also be possible to use the sandbox name instead (--sandbox-name) as an alternative.

## Features
- creating a sandbox defaults to copying `cwd` to the sandbox /workdir (can be disabled via a flag), respecting .gitignore but including .git. If the sandbox is created with a name, the sandbox will be named `{{NAME}}-{{SANDBOX_ID}}`
- creating a sandbox sets up git for the sandbox including the user config (email and name)
- creating a sandbox can be done in parallel
- multi threading is used to leverage the speed of python 3.14 free threading build
- sandboxes can be ssh'ed into. On request for a sandbox SSH connection info is printed to stdout.