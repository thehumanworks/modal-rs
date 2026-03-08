# Integration Validation

Use this runbook when a task changes behavior that should be exercised against a real workflow.

Validate that this harness guidance is still wired correctly with:

```bash
python3 scripts/validate-agent-harness.py
```

Common workflow shortcuts live in the repo `justfile`:

```bash
just verify
just pre-commit
just integration-ssh <existing-app-name>
just install-hooks
```

## When Validation Is Required

Run an automated integration test or a manual integration smoke test before claiming completion if the task affects:

- CLI behavior
- runtime behavior
- auth or config resolution
- networking or tunnels
- sandbox lifecycle or exec behavior
- persistence or remote object lifecycle
- any external integration with Modal services

Unit tests, lint, and build checks are still required, but they do not replace a live validation when a real execution path exists.

## Validation Order

1. Run the normal local verification ladder first.
2. Decide whether an automated integration test already exists.
3. If not, run the smallest practical manual smoke test against the real workflow.
4. Verify the user-visible result.
5. Clean up all resources created during the test.
6. Report the validation evidence and cleanup result in the final response.

## Sandbox Validation

For sandbox-based checks:

1. Obtain a Codex-compatible image ID:

```bash
agpy i id --codex
```

2. Create the smallest sandbox fixture that can exercise the changed behavior.
3. Run the changed command or workflow against that sandbox.
4. Verify the observable result, not just process exit.
5. Terminate the sandbox and remove any other temporary resources immediately after validation.

### `modalrs sandbox ssh` automated test

The CLI SSH subcommand has a live ignored integration test:

```bash
MODALRS_CLI_SSH_TEST_APP=<existing-app-name> \
cargo test -p modalrs-cli --test sandbox_ssh_live -- --ignored --nocapture
```

Equivalent `just` entry point:

```bash
just integration-ssh <existing-app-name>
```

Notes:

- The test shells out to the real `modalrs` binary.
- It uses `agpy i id --codex` unless `MODALRS_CLI_SSH_TEST_IMAGE_ID` is set.
- It uses `~/.ssh/id_ed25519.pub` or `~/.ssh/id_rsa.pub` unless `MODALRS_CLI_SSH_TEST_PUBKEY` is set.
- It creates a sandbox, runs `modalrs sandbox ssh <sandbox-id>`, asserts that an SSH command is returned, and terminates the sandbox in cleanup.

## Cleanup Requirements

Agents must clean up every temporary resource created during validation, including:

- sandboxes
- apps
- volumes
- secrets
- queues
- environments
- any other temporary Modal resources created for the test

If cleanup fails:

- report the exact resource identifier;
- report the cleanup command or action attempted;
- report what still exists and the remaining risk.

## Final Response Contract

When integration validation was required, the final response must include:

- validation type: automated integration test or manual smoke test
- commands run
- observed result
- resources created
- cleanup result

If integration validation could not be run, the final response must say that explicitly and list the missing validation.

## Pre-commit Hooks

Install the tracked Git hook with:

```bash
just install-hooks
```

The `.githooks/pre-commit` hook runs:

```bash
just pre-commit
```

That hook is intentionally limited to harness validation, formatting checks, lints, and tests. It does **not** run live integration tests.
