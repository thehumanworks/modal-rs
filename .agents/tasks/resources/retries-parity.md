# Retries Policy Parity Notes (Go + JS)

This file covers the `Retries` policy object used for Modal Function/Cls configuration
(this is separate from client-side gRPC retry middleware).

## Primary References

- JS: `gh://modal-labs/libmodal/modal-js/src/retries.ts`
- Go: `gh://modal-labs/libmodal/modal-go/retries.go`
- Docs: `core/046-retries.md` (via `modal` skill)

## JS: Retries Class

From `modal-js/src/retries.ts`:

- Fields:
  - `maxRetries` (0..10)
  - `backoffCoefficient` (default 2.0, must be 1.0..10.0)
  - `initialDelayMs` (default 1000, must be 0..60000)
  - `maxDelayMs` (default 60000, must be 1000..60000)
- `parseRetries(retries)` accepts:
  - `undefined` -> `undefined`
  - `number` -> validated int 0..10; produces `Retries{ maxRetries=n, backoffCoefficient=1.0, initialDelayMs=1000 }`
  - `Retries` instance -> used as-is

## Go: Retries Struct

From `modal-go/retries.go`:

- `NewRetries(maxRetries, params?)` with defaults:
  - `backoffCoefficient = 2.0`
  - `initialDelay = 1s`
  - `maxDelay = 60s`
- Validations:
  - `maxRetries` 0..10
  - `backoffCoefficient` 1.0..10.0
  - `initialDelay` 0..60s
  - `maxDelay` 1s..60s

## Rust parity implication

- Provide a `Retries` type that matches the allowed ranges and defaults.
- Allow ergonomic construction equivalent to both:
  - "number of retries" shorthand, and
  - explicit policy object
- Encode the policy into the relevant proto fields when configuring Functions and Cls.

