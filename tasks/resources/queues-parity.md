# Queues Parity Notes (Go + JS)

This file captures libmodal-go and libmodal-js queue behaviors that Rust should match.

## Primary References

- JS: `gh://modal-labs/libmodal/modal-js/src/queue.ts`
- JS pickle: `gh://modal-labs/libmodal/modal-js/src/pickle.ts`
- Go: `gh://modal-labs/libmodal/modal-go/queue.go`
- Go pickle helpers: `gh://modal-labs/libmodal/modal-go/serialization_test.go` (plus internal pickle helpers referenced from queue)
- Docs: `core/041-queues.md` (via `modal` skill)

## Surface Area

### QueueService

- `ephemeral(environment?) -> Queue`
- `fromName(name, { environment?, createIfMissing? }) -> Queue`
- `delete(name, { environment?, allowMissing? })`

### Queue object

- `clear({ partition?, all? })`
- `get({ timeoutMs?, partition? }) -> item`
- `getMany(n, { timeoutMs?, partition? }) -> items[]`
- `put(item, { timeoutMs?, partition?, partitionTtlMs? })`
- `putMany(items[], { timeoutMs?, partition?, partitionTtlMs? })`
- `len({ partition?, total? }) -> number`
- `iterate({ itemPollTimeoutMs?, partition? }) -> async stream/iterator`
- `closeEphemeral()` (ephemeral queues only; stops heartbeat / deletes queue server-side)

## Encoding Format (Important)

Both Go and JS serialize queue items using Python pickle:
- JS: `pickleEncode`/`pickleDecode` from `src/pickle.ts`
- Go: `pickleSerialize`/`pickleDeserialize` (used by queue implementation)

Rust parity implication:
- queue values must be encoded/decoded with Python pickle for cross-language compatibility.

## Partitions (Validation)

Partition keys are passed as bytes:
- default partition: empty byte string
- non-empty partition keys must be 1-64 bytes (UTF-8 in JS; `[]byte(partition)` in Go)

Invalid partition length -> `InvalidError`.

## Get Semantics (Timeout Loop)

`get` / `getMany` implement a polling loop:
- underlying RPC: `QueueGet(queueId, partitionKey, timeout=<pollTimeoutSeconds>, nValues=<n>)`
- poll timeout is capped at ~50 seconds per call
- if the caller supplies `timeoutMs` (Go: `Timeout *time.Duration`):
  - keep polling until timeout elapses
  - if timeout elapses without receiving any values, raise `QueueEmptyError`

Rust parity implication:
- do not rely on a single gRPC deadline; implement the poll loop and return `QueueEmptyError`.

## Put Semantics (Backoff Loop)

`put` / `putMany` implement retries when the queue is full:
- underlying RPC: `QueuePut(queueId, values, partitionKey, partitionTtlSeconds)`
- if RPC returns `RESOURCE_EXHAUSTED`, treat as "queue full" and retry with exponential backoff:
  - initial ~100ms, doubling up to 30s cap
  - stop when caller timeout elapses -> raise `QueueFullError`

Default partition TTL:
- JS: 24 hours (`partitionTtlMs` default)
- Go: 24 hours (`PartitionTTL` default)

Rust parity implication:
- implement the backoff loop; map `RESOURCE_EXHAUSTED` to queue-full retry behavior.

## Iterate Semantics (Non-mutating)

`iterate` uses `QueueNextItems` with `lastEntryId`:
- polls until `itemPollTimeoutMs` elapses without any new items
- yields decoded values for each returned item and updates `lastEntryId`

Rust parity implication:
- implement an iterator/stream that uses `last_entry_id` to resume.

