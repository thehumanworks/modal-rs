# Dicts Parity Notes (Rust SDK)

Goal: implement a Rust SDK surface for Modal Dicts that matches Go/JS behavior as closely as possible,
using Python + docs for semantics where needed.

References:
- Modal docs: `core/040-dicts.md` (see `tasks/resources/modal-docs.md`) [ref: R-DOC-DICTS]
- API proto: `crates/modal-rs/src/api.proto` (RPCs: `DictGetOrCreate`, `DictList`, `DictGet`, `DictUpdate`, `DictPop`, `DictLen`, `DictContains`, `DictClear`, `DictDelete`, `DictContents`, `DictHeartbeat`)

## Semantics to Match

- Values are serialized with **cloudpickle** in Python; Go/JS also use pickle-style encoding for cross-language
  compatibility. If full cloudpickle parity is not feasible in Rust, provide:
  - a "raw bytes" API that is correct for all clients, and
  - best-effort helpers for string/JSON payloads, clearly documented.

- Dicts are network resources with latency; provide async APIs and streaming for contents.

- Resource lifecycle:
  - `from_name(name, create_if_missing)` style lookup/create
  - ephemeral Dicts require heartbeat until closed

## Suggested Rust Surface (sketch)

- `DictService::from_name(name, env, options)` -> `Dict`
- `DictService::ephemeral(env, options)` -> `Dict` + heartbeat
- `DictService::list(env, options)` -> `Vec<DictInfo>`
- `DictService::delete(dict_id, options)` (allow_missing)

- `Dict::{get, put/update, pop, clear, len, contains, items/keys/values streams}`
  - Prefer `bytes` APIs as the core.
  - Provide ergonomic helpers for `String` keys and `serde_json::Value` where possible.

