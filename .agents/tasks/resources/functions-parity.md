# Functions / Invocation / FunctionCall Parity Notes (Go + JS)

This file captures the public surface and the underlying mechanics in Go/JS
for calling deployed Modal functions from non-Python SDKs.

## Primary References

- JS: `gh://modal-labs/libmodal/modal-js/src/function.ts`
- JS: `gh://modal-labs/libmodal/modal-js/src/invocation.ts`
- JS: `gh://modal-labs/libmodal/modal-js/src/function_call.ts`
- JS: `gh://modal-labs/libmodal/modal-js/src/serialization.ts`
- JS: `gh://modal-labs/libmodal/modal-js/src/pickle.ts`
- JS: `gh://modal-labs/libmodal/modal-js/src/retries.ts`
- Go: `gh://modal-labs/libmodal/modal-go/function.go`
- Go: `gh://modal-labs/libmodal/modal-go/invocation.go`
- Go: `gh://modal-labs/libmodal/modal-go/function_call.go`
- Docs: `core/016-trigger-functions.md` (invocation semantics), `core/046-retries.md`

## Public Surface

### Lookup

- `client.functions.fromName(appName, functionName, params?)`:
  - rejects `Cls` method lookup via `functions.fromName("Cls.method")` and instructs using Cls API.

### Call Patterns

- sync: `function.remote(args?, kwargs?) -> output`
- async: `function.spawn(args?, kwargs?) -> FunctionCall`
- map: implemented via `FunctionMap` + input-plane `MapStartOrContinue/MapAwait` (Go does; JS supports a similar concept via invocation helpers).

### Webhook Restriction

If a function has `web_url` (webhook), Go/JS error if user tries `.remote()` or `.spawn()` and suggest calling the web URL instead.

## Encoding / Formats

Both Go and JS use CBOR and Python pickle for compatibility:

- CBOR encodes `[args, kwargs]` (including time support in Go encoder).
- Pickle is used for some output compatibility and/or fallback.
- If input payload exceeds a threshold (JS uses 2MiB), they upload as a blob and send blob id rather than inline bytes.

Rust parity likely needs:
- CBOR encoding matching Go/JS
- Pickle support for basic types (enough for common outputs)
- blob upload path for large inputs

## Invocation Model

Go/JS distinguish:
- control-plane invocation (default)
- input-plane invocation if handle metadata provides an input plane URL

They implement:
- output awaiting (polling/streaming)
- retry on internal failures up to a max system retry count

## FunctionCall

FunctionCall is an ID handle that supports:
- fetch/get status
- cancel
- await outputs / stream outputs

Rust parity should expose a similar handle + service.

