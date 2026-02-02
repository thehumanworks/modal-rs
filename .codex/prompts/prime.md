# Prime: Sandbox Filesystem (Modal Sandboxes)

## Task
Prime knowledge across `modal-client` (Python), `libmodal` (`modal-go`, `modal-js`) and local `modal-rs` to design sandbox file transfer for `modalrs`: copy/upload, download, overwrite, delete files/directories to/from a Sandbox without relying on Volumes.

## Confidence Metrics (CM)
- CM1: Identify the exact RPCs + request/response shapes used for sandbox filesystem access. (status: met)
- CM2: Understand output encoding/semantics (e.g., JSON vs protobuf) for `ls`/`watch` and file data. (status: met)
- CM3: Know practical limits/chunking patterns used by upstream SDKs (Python/JS/Go). (status: met)
- CM4: Have a concrete CLI + SDK design that maps the desired UX to the RPCs, including directory recursion strategy. (status: met)

## Knowledge Required (KR)
- KR1: How to get a Sandbox task id from sandbox id (RPC + params).
- KR2: Sandbox filesystem RPCs: open/read/write/flush/close/seek/ls/mkdir/rm/watch.
- KR3: Error signaling (where errors appear; how to map error codes).
- KR4: Output encoding for `ls` and `watch`.
- KR5: File transfer constraints (chunk sizes, per-request size limits) and retry behavior.

## Knowledge Gaps (KG)
- None remaining (upstream Go/JS do not expose dir helpers; Python exposes `ls/mkdir/rm/watch`; recursion can be implemented by probing `open`/`ls` errors).

## Stop Condition
Stop priming and move to implementation/proposal once: |KG|/|KR| < 10%.

Current: 0/5 = 0% (stop condition met).
