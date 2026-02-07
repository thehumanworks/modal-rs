# Sandbox Parity Notes (Go + JS)

This file collects the key sandbox behaviors/options from libmodal-go and libmodal-js
to drive Rust parity work.

## Primary References

- JS: `gh://modal-labs/libmodal/modal-js/src/sandbox.ts`
- JS: `gh://modal-labs/libmodal/modal-js/src/task_command_router_client.ts`
- JS: `gh://modal-labs/libmodal/modal-js/src/sandbox_filesystem.ts`
- JS: `gh://modal-labs/libmodal/modal-js/src/streams.ts`
- Go: `gh://modal-labs/libmodal/modal-go/sandbox.go`
- Go: `gh://modal-labs/libmodal/modal-go/sandbox_filesystem.go`
- Docs: `core/019-sandboxes.md`..`core/023-sandbox-snapshots.md` (via `modal` skill)

## Sandbox Create Options (What Rust Should Expose)

From JS `SandboxCreateParams` and Go `SandboxCreateParams`:

- resources: cpu/cpuLimit, memoryMiB/memoryLimitMiB, gpu
- timeouts: timeoutMs/Timeout (whole seconds), idleTimeoutMs/IdleTimeout (whole seconds)
- workdir: absolute path
- command: entrypoint args
- env + secrets (merge env -> ephemeral secret helper)
- volumes: mount path -> volume id (+ readOnly, allowBackgroundCommits)
- cloudBucketMounts: mount path -> CloudBucketMount proto
- pty: enable pty
- ports: encrypted, h2, unencrypted
- networking: blockNetwork vs cidrAllowlist (mutually exclusive)
- placement: cloud + regions (scheduler placement)
- verbose, name, proxy, experimentalOptions (validated to proto-compatible types)

Both Go and JS validate:
- workdir absolute
- timeout/idleTimeout are non-negative and whole seconds
- blockNetwork cannot be combined with cidrAllowlist

## Sandbox Exec + Streams

Both Go and JS exec via Task Command Router:

Flow:
1) `SandboxGetTaskId` (wait until ready)
2) `TaskGetCommandRouterAccess` -> `{ url, jwt }`
3) TaskCommandRouter RPCs: `TaskExecStart`, `TaskExecStdioRead` (stream), `TaskExecStdinWrite`, `TaskExecWait`

Parity expectations:
- return a process handle with:
  - stdout/stderr read streams (text/binary)
  - stdin write stream (supports EOF)
  - wait()/poll() exit status
- support stdio behavior: pipe/ignore and stderr->stdout merge

Sandbox base process stdio (not exec):
- stdout/stderr come from `SandboxGetLogs` (streaming, last_entry_id resume)
- stdin writes via `SandboxStdinWrite`

## Tunnels / Snapshot / Connect Token

- `SandboxGetTunnels` -> container port -> host/port mapping (plus unencrypted variants).
- `SandboxSnapshotFs` -> image_id (filesystem snapshot).
- `SandboxCreateConnectToken` -> url + token (connect credentials).

## Filesystem Helpers

JS/Go expose sandbox file helpers that run through:
- control-plane filesystem exec, and/or
- Task Command Router `TaskMountDirectory` / `TaskSnapshotDirectory`.

