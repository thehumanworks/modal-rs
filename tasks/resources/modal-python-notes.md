# Modal Python SDK Notes (Semantic Reference)

Source: `gh://modal-labs/modal-client`

The parity target is Go/JS, but the Python SDK is useful when Go/JS omit details
or when a behavior is ambiguous.

## Volume v1 vs v2

Python supports multiple VolumeFS versions and selects code paths by version:

- v1 upload uses `VolumePutFilesRequest` and a `MountPutFile` staging flow.
  - See: `modal/volume.py` (`_VolumeUploadContextManager`)
  - Uses `MountPutFileRequest` and then `VolumePutFilesRequest(volume_id, files=MountFile[])`.
- v2 upload uses `VolumePutFiles2Request` (8MiB block hashing + HTTP PUTs).
  - See: `modal/volume.py` (`_VolumeUploadContextManager2`)
- Download uses `VolumeGetFile2Request` and HTTP GETs over returned `get_urls`.
  - See: `modal/volume.py` (`read_file`)

Implication for Rust:
- If Rust implements v2 helpers (PutFiles2/GetFile2/CopyFiles2), it should either:
  - require v2 volumes and fail fast with a clear error, OR
  - implement v1 fallback behavior.

## Sandbox Exec Paths

Python can exec either through:

- Control-plane container exec RPCs, OR
- Task Command Router (direct worker access) with JWT.

See: `modal/sandbox.py` and `modal/container_process.py`.

Implication for Rust:
- Prefer the Task Command Router path (matches JS) for streaming stdio and interactive semantics.

