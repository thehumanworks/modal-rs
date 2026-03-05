# AGENTS.md

Context for AI coding agents working in the `crates/modal-rs` SDK crate.

## Start here

Treat this file as an index. The system of record for repository knowledge is under `docs/`.

- Architecture map: `../../docs/architecture/ARCHITECTURE.md`
- Design docs + beliefs: `../../docs/design-docs/`
- Product and parity specs: `../../docs/product-specs/`
- Cross-SDK references: `../../docs/references/`
- Execution plans and debt: `../../docs/exec-plans/`
- Quality scorecard: `../../docs/quality/QUALITY_SCORE.md`
- ADR history: `adrs/`

## Crate structure

```text
crates/modal-rs/
├── build.rs
├── Cargo.toml
├── README.md
├── adrs/
├── examples/
└── src/
    ├── lib.rs
    ├── client.rs
    ├── app.rs
    ├── function.rs
    ├── image.rs
    ├── secret.rs
    ├── volume.rs
    ├── sandbox.rs
    ├── dict.rs
    ├── environment.rs
    ├── output.rs
    ├── api.proto
    └── task_command_router.proto
```

## Guardrails

- Keep changes scoped to `modal-rs` unless explicitly asked otherwise.
- Update relevant docs in `../../docs/` when behavior or API surface changes.
- Keep examples and docs aligned with published crate behavior.

## Core implementation notes

- `ModalClient::connect()` configuration precedence:
  1. `MODAL_CONFIG_PATH` for config file location.
  2. `MODAL_PROFILE`, otherwise the first `active = true` profile.
  3. Env overrides: `MODAL_SERVER_URL`, `MODAL_TOKEN_ID`, `MODAL_TOKEN_SECRET`,
     `MODAL_ENVIRONMENT`, `MODAL_IMAGE_BUILDER_VERSION`, `MODAL_LOGLEVEL`,
     `MODAL_TASK_COMMAND_ROUTER_INSECURE`.
- Sandbox exec uses Task Command Router:
  - `SandboxGetTaskId` -> `TaskGetCommandRouterAccess` -> `TaskExecStart` /
    `TaskExecStdioRead` / `TaskExecWait`.
- Dict serialization parity:
  - Dict keys use Protocol 4 (`pickle::encode_string_proto4`).
  - Dict values use Protocol 2.
- Output streaming:
  - Use `output::enable_output` / `enable_output_with` when log output is required.

## Testing

```bash
cargo test -p modal-rs
```

Prefer deterministic offline tests; gate live integration tests with `#[ignore]`.
