# Integration Validation

Use this runbook when a task changes behavior that should be exercised against a real workflow.

Validate that this harness guidance is still wired correctly with:

```bash
python3 scripts/validate-agent-harness.py
```

Common workflow shortcuts live in the repo `Makefile`:

```bash
make verify
make pre-commit
make integration APP=<existing-app-name>
make install-hooks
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
3. If the feature adds a new way to integrate with Modal or a new Modal integration point, add an automated ignored integration test for that path.
4. Run the full integration suite for the affected area.
5. If no automated harness exists yet, run the smallest practical manual smoke test against the real workflow.
6. Verify the user-visible result.
7. Clean up all resources created during the test.
8. Report the validation evidence and cleanup result in the final response.

### Proactive Unblocking Before Declaring a Blocker

If validation initially fails due to missing fixtures or environment variables, do not stop at the first missing input. Agents are expected to try to unblock validation from local context before reporting a blocker.

Required proactive discovery attempts (as applicable):

- verify Modal auth/profile presence (`~/.modal.toml`, `MODAL_PROFILE`, `MODAL_ENVIRONMENT`);
- resolve an image ID (`agpy i id --codex` or an equivalent known image source);
- resolve an existing app fixture (`modalrs app list --json`);
- resolve an existing secret fixture (`modalrs secret list --json`);
- resolve a public key source (`~/.ssh/id_ed25519.pub`, `~/.ssh/id_rsa.pub`, or explicit test env override).

Only after these attempts fail should validation be reported as blocked. When blocked, include the exact discovery commands tried and the exact blocking error output.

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

### `modalrs-cli` integration suite

The `modalrs-cli` live integration entry point should run the full ignored integration-test suite:

```bash
MODALRS_CLI_SSH_TEST_APP=<existing-app-name> \
cargo test -p modalrs-cli --tests -- --ignored --nocapture
```

Equivalent `make` entry point:

```bash
make integration APP=<existing-app-name>
```

Notes:

- Today this suite contains live SSH tests in `crates/modalrs-cli/tests/sandbox_ssh_live.rs` and live shell tests in `crates/modalrs-cli/tests/shell_live.rs`.
- The `agent codex` live suite lives in `crates/modalrs-cli/tests/agent_codex_live.rs`; it resolves the image id from `MODALRS_CLI_AGENT_CODEX_TEST_IMAGE_ID` or the stored `modal_rs::agent_images` Codex image id, creates `modalrs sandbox up --agent codex` sandboxes, and prefers `modalrs sandbox terminate` before SDK cleanup fallback.
- Future ignored integration tests for `modalrs-cli` should join this suite automatically through the `cargo test -p modalrs-cli --tests -- --ignored --nocapture` command.
- When a new `modalrs-cli` feature adds a new way to integrate with Modal, add a corresponding ignored integration test in `crates/modalrs-cli/tests/` and make sure it passes through this suite command.
- The SSH test shells out to the real `modalrs` binary.
- It uses `agpy i id --codex` unless `MODALRS_CLI_SSH_TEST_IMAGE_ID` is set.
- It uses `~/.ssh/id_ed25519.pub` or `~/.ssh/id_rsa.pub` unless `MODALRS_CLI_SSH_TEST_PUBKEY` is set.
- It creates a sandbox, runs `modalrs sandbox ssh <sandbox-id>`, asserts that an SSH command is returned, and terminates the sandbox in cleanup.
- The shell tests require `MODALRS_CLI_SSH_TEST_APP` and an image id (`MODALRS_CLI_SSH_TEST_IMAGE_ID` or `agpy i id --codex`), then validate both `modalrs shell <sb-id>` attach and `modalrs shell <im-id>` launch flows, including cleanup.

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
make install-hooks
```

The `.githooks/pre-commit` hook runs:

```bash
make pre-commit
```

That hook is intentionally limited to harness validation, formatting checks, lints, and tests. It does **not** run live integration tests.
