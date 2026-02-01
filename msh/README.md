# msh — Modal Rust CLI

`msh` is the Rust CLI companion to the `modal-rs` SDK. It mirrors the `modal` CLI surface and adds
developer-focused sandbox utilities.

## Current State

Implemented (non-exhaustive):
- `config`, `profile`
- `secret` (create/delete/update), `volume` (get/put/list/cp/rm, recursive get)
- `sandbox` (create/list/exec/logs/wait/terminate/ssh)
- `image` (build)
- `tui` (dashboard, live sandboxes/volumes, volume browse/preview, delete/download, enter sandbox)
- `shell` (interactive PTY, **sandbox IDs only**)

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
msh volume list

# Create a volume and upload a file
msh volume create my-vol
msh volume put my-vol ./local.txt /remote.txt

# Delete a secret (confirmation required unless --yes)
msh secret delete my-secret --yes

# Create a sandbox and open an interactive shell
sb_id=$(msh sandbox create my-sandbox)
msh shell "$sb_id"

# Create a sandbox without a name
sb_id=$(msh sandbox create)

# Create a sandbox with multiple volumes
sb_id=$(msh sandbox create my-sandbox --volume my-vol:/workdir --volume data:/mnt/data)

# Create a sandbox with secrets
sb_id=$(msh sandbox create my-sandbox --modal-secret my-secret --local-secret API_TOKEN)

# Start sshd and print SSH connection info
msh sandbox ssh "$sb_id"
#
# Or create with --ssh to open port 22 and print the SSH command.
# (Sandbox ID is still printed to stdout; SSH info prints to stderr.)
sb_id=$(msh sandbox create my-sandbox --ssh)
#
# If you pass --local-secret KEY, the SSH command will include:
#   -o SendEnv=KEY

# Tail sandbox logs
msh sandbox logs "$sb_id" --follow

# Build an image from a Dockerfile
image_id=$(msh image build --context .)

# Build an image without a Dockerfile
image_id=$(msh image build --from ubuntu:22.04 --command "RUN apt-get update")

# Update (upsert) a named secret
msh secret update my-secret KEY=value --from-dotenv .env

# Recursively download a volume directory
msh volume get my-vol /data --recursive ./data
```

## Shell

`msh shell` opens an interactive PTY session in a sandbox and streams stdin/stdout/stderr.
Currently supported:
- Sandbox IDs only (`sb-...`).
- Requires a TTY.
- PTY size is set once at start (no resize RPC available).
- Stdin is micro-batched (3ms / 4KiB) for responsiveness.

## Build & Test

```bash
cargo build -p msh
cargo test -p msh
```

Note: protobuf compilation requires `protoc` on your `PATH` when building `modal-rs`.

## Performance Bench (Optional)

There is an ignored microbench for stdin batching:

```bash
cargo test -p msh -- --ignored bench_batcher_throughput
```

## Related Docs

- `msh/TASKS.md` — task list and roadmap
- `specs/` — CLI parity specs
