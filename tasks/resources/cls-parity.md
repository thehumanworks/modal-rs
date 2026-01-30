# Cls Parity Notes (Go + JS)

This file captures the public Cls surface and key implementation details
from libmodal-go and libmodal-js.

## Primary References

- JS: `gh://modal-labs/libmodal/modal-js/src/cls.ts`
- JS: `gh://modal-labs/libmodal/modal-js/src/retries.ts` (Retries policy)
- Go: `gh://modal-labs/libmodal/modal-go/cls.go`
- Docs: `core/016-trigger-functions.md` (invocation semantics), `core/046-retries.md`

## Surface Area

### ClsService

- `fromName(appName, clsName, { environment?, createIfMissing? }) -> Cls`

Lookup behavior:
- Go/JS fetch the "service function" with tag `${ClsName}.*` via `FunctionGet`.
- Extract `handle_metadata.class_parameter_info.schema`.
- Validate parameter format (JS requires proto format when schema is non-empty).

### Cls object

- `instance(parameters?) -> ClsInstance`
- `withOptions({ cpu, memoryMiB, gpu, env, secrets, volumes, retries, autoscaler, timeoutMs, ... }) -> Cls`
- `withConcurrency({ maxInputs, targetInputs? }) -> Cls`
- `withBatching({ maxBatchSize, waitMs }) -> Cls`

### ClsInstance

- holds a map of method name -> `Function_` handle
- methods come from `handle_metadata.method_handle_metadata`

## Parameter Binding Mechanics

Go/JS bind class parameters via `FunctionBindParams`:

1. Build a `ClassParameterSet` from the schema and provided parameter values.
2. Sort parameters deterministically (JS sorts by name, matching Python deterministic proto serialization).
3. Build `FunctionOptions` from runtime overrides.
4. Call `FunctionBindParams(service_function_id, serialized_params, function_options, environment_name)`.
5. Receive `bound_function_id`.

The bound function id is then used as the base for instance methods.

Rust parity implication:
- implement deterministic parameter encoding compatible with Go/JS and Modal server expectations.

## Runtime Overrides

Go/JS support overriding:
- resources: cpu/cpuLimit, memoryMiB/memoryLimitMiB, gpu
- env + secrets (merge env -> ephemeral secret; then only secret IDs)
- volumes (mount path -> VolumeMount proto with readOnly and allowBackgroundCommits)
- retries policy (`Retries` / `FunctionRetryPolicy`)
- autoscaler settings (max/buffer/scaledown window)
- timeoutMs

Rust parity implication:
- mirror the override set and validation rules where applicable.

