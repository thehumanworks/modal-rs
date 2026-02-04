# modalrs — Modal Rust CLI

`modalrs` is the Rust CLI companion to the `modal-rs` SDK. It mirrors the `modal` CLI surface and adds
developer-focused sandbox utilities.

## Current State

Implemented (non-exhaustive):
- `config`, `profile`, `alias`
- `secret` (create/delete/update), `volume` (get/put/list/cp/rm, recursive get)
- `sandbox` (create/list/exec/logs/wait/terminate/ssh)
- `image` (build)
- `tui` (dashboard, live sandboxes/volumes, volume browse/preview, delete/download, enter sandbox)
- `shell` (interactive PTY, **sandbox IDs only**)
- `web` (browser-based terminal UI)

Stubs / not yet implemented:
- `app`, `deploy`, `run`, `serve`, `launch`, `container`, `environment`, `token`, `setup`
- `dict`, `queue` (blocked on SDK support)

## Environment Resolution

If `--env` is not provided:
1) Use profile default / `MODAL_ENVIRONMENT` if set.
2) Otherwise list environments; if there is **exactly one**, use it (typically `main`).
3) If multiple exist, error and require `--env`.

## Usage Examples

```bash
# List volumes
modalrs volume list

# Create a volume and upload a file
modalrs volume create my-vol
modalrs volume put my-vol ./local.txt /remote.txt

# Delete a secret (confirmation required unless --yes)
modalrs secret delete my-secret --yes

# Create a sandbox and open an interactive shell
sb_id=$(modalrs sandbox create my-sandbox)
modalrs shell "$sb_id"

# Create a sandbox and stream logs to stdout
sb_id=$(modalrs --verbose sandbox create my-sandbox)

# Create a sandbox without a name
sb_id=$(modalrs sandbox create)

# Create a sandbox with multiple volumes
sb_id=$(modalrs sandbox create my-sandbox --volume my-vol:/workdir --volume data:/mnt/data)

# Create a sandbox and upload the current directory to the sandbox filesystem
sb_id=$(modalrs sandbox create my-sandbox --upload-cwd)

# Create a sandbox and upload the current directory to a mounted volume
sb_id=$(modalrs sandbox create my-sandbox --volume my-vol:/workdir --upload-cwd)

# Create a sandbox with secrets
sb_id=$(modalrs sandbox create my-sandbox --modal-secret my-secret --local-secret API_TOKEN)

# Prepare a sandbox for SSH without waiting for the tunnel.
sb_id=$(modalrs sandbox create my-sandbox --ssh-ready --pub-key-source ~/.ssh/id_ed25519.pub)
#
# Later, wait for tunnel info (and optionally connect).
modalrs sandbox ssh "$sb_id"
modalrs sandbox ssh "$sb_id" --connect
#
# If you need to (re)install keys or restart sshd on an existing sandbox:
modalrs sandbox ssh "$sb_id" --pub-key-source ~/.ssh/id_ed25519.pub
#
# Or fetch keys from a URL.
modalrs sandbox ssh "$sb_id" --pub-key-source https://sshid.io/thehuman
#
# Or create with --ssh to open port 22 and print the SSH command immediately.
# (Sandbox ID is still printed to stdout; SSH info prints to stderr.)
sb_id=$(modalrs sandbox create my-sandbox --ssh --pub-key-source ~/.ssh/id_ed25519.pub)
#
# If you pass --local-secret KEY (or --secret-key on `sandbox ssh`), the SSH
# command will include:
#   -o SendEnv=KEY
#
# Note: --pub-key-source file paths are read on the machine running modalrs.
# If you're running modalrs inside Modal, prefer an https URL.

# Tail sandbox logs
modalrs sandbox logs "$sb_id" --follow

# Build an image with verbose logs
modalrs --verbose image build --context .

# Build an image from a Dockerfile
image_id=$(modalrs image build --context .)

# Build an image without a Dockerfile
image_id=$(modalrs image build --from ubuntu:22.04 --command "RUN apt-get update")

# Build an agent image (stored in Modal Dict `image-config`)
agent_image_id=$(modalrs image agent build codex)

# Get the latest agent image ID (builds if missing)
agent_image_id=$(modalrs image agent get codex)

# Manually set the stored agent image ID
modalrs image agent set codex im-xxx

# Use an agent alias when creating a sandbox
sb_id=$(modalrs sandbox create my-sandbox --image codex)

# Update (upsert) a named secret
modalrs secret update my-secret KEY=value --from-dotenv .env

# Recursively download a volume directory
modalrs volume get my-vol /data --recursive ./data

# Save and run a command alias
modalrs alias set vols volume list --json
modalrs alias run vols
```

## Aliases

Aliases are stored in `~/.config/modalrs/aliases.toml` by default. Override the location with
`MODALRS_ALIAS_PATH`.

## Shell

`modalrs shell` opens an interactive PTY session in a sandbox and streams stdin/stdout/stderr.
Currently supported:
- Sandbox IDs only (`sb-...`).
- Requires a TTY.
- PTY size is set once at start (no resize RPC available).
- Stdin is micro-batched (3ms / 4KiB) for responsiveness.

## Web UI

`modalrs web` launches a local web server with a browser-based terminal interface for sandboxes.

```bash
# Start web UI on default port (3000)
modalrs web

# Custom port
modalrs web -p 8080

# Open browser automatically
modalrs web --open
```

The web UI provides:
- Sandbox list with real-time status
- Multi-tab terminal sessions with WebSocket-based PTY
- Token-based authentication (credentials stored in browser session)

Frontend development:
```bash
cd modalrs/web
npm install
npm run dev   # Dev server with HMR
npm run build # Production build
```

## Build & Test

```bash
cargo build -p modalrs
cargo test -p modalrs
```

Note: protobuf compilation requires `protoc` on your `PATH` when building `modal-rs`.

## Performance Bench (Optional)

There is an ignored microbench for stdin batching:

```bash
cargo test -p modalrs -- --ignored bench_batcher_throughput
```

## Related Docs

- `modalrs/TASKS.md` — task list and roadmap
- `specs/` — CLI parity specs
