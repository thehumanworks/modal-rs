# Volumes Parity Notes (Go + JS + Python semantics)

This file captures libmodal-go and libmodal-js volume behaviors that Rust should match.

## Primary References

- JS: `gh://modal-labs/libmodal/modal-js/src/volume.ts`
- JS: `gh://modal-labs/libmodal/modal-js/src/sandbox.ts` (volume mounts in sandbox create proto)
- Go: `gh://modal-labs/libmodal/modal-go/volume.go`
- Go: `gh://modal-labs/libmodal/modal-go/sandbox.go` (volume mounts in sandbox create proto)
- Python semantics: `gh://modal-labs/modal-client/modal/volume.py` (v1 vs v2 FS behavior)
- Docs: `core/037-volumes.md` (via `modal` skill)

## Surface Area

### VolumeService

- `fromName(name, { environment?, createIfMissing? }) -> Volume`
- `ephemeral({ environment? }) -> Volume` (nameless, heartbeat-managed)
- `delete(name, { environment?, allowMissing? })`

### Volume object

- `readOnly() -> Volume` (clone/flag)
- `isReadOnly -> bool`
- `closeEphemeral()` (ephemeral volumes only; stops heartbeat / deletes volume server-side)

## Sandbox Mount Semantics

In sandbox create request, Go/JS translate mounts as:
- mountPath -> VolumeMount proto:
  - `volumeId`
  - `mountPath`
  - `readOnly` (from `volume.isReadOnly`)
  - `allowBackgroundCommits: true` (Go/JS currently hardcode true)

Rust parity implication:
- volume mounts should carry read-only flag into the proto.
- default `allow_background_commits` should match Go/JS.

## Ephemeral Volumes

Go/JS implement ephemeral volumes as:
- create with `ObjectCreationType = EPHEMERAL`
- start a background heartbeat loop calling `VolumeHeartbeat(volumeId)`
- stop heartbeat on `closeEphemeral()`

Rust parity implication:
- ephemeral volumes should have a handle that can stop its heartbeat.

## Volume FS Versions (Python semantics)

Go/JS volume API does not expose file upload/download helpers; Python does.
Python distinguishes volume FS versions:
- v1 supports a different upload flow (`VolumePutFilesRequest` with mount staging)
- v2 supports block hashing upload and signed URLs (`VolumePutFiles2`, `VolumeGetFile2`, `VolumeCopyFiles2`)

Rust parity implication:
- if Rust provides v2 helpers, it should either:
  - fail fast on v1 volumes with a clear error, or
  - implement v1 fallback.

