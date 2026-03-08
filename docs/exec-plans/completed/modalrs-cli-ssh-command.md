# modalrs CLI SSH Command

Date: 2026-03-08

## Scope

Add a top-level `modalrs ssh <sandbox-id>` utility that:

- starts sandbox `sshd`,
- prints `ssh root@HOST -p PORT` when startup succeeds,
- auto-loads `~/.ssh/id_ed25519.pub` or `~/.ssh/id_rsa.pub` when `--pubkey` is omitted.

## Changes

- Added `ssh` to the top-level `clap` command tree in `crates/modalrs-cli/src/cli.rs`.
- Added `ops::sandbox_ssh_command` in `crates/modalrs-cli/src/ops/mod.rs` to resolve public-key sources, call `Sandbox::start_ssh_tunnel`, and format the connection string.
- Added parser and helper unit tests for the new command shape and SSH command formatting/default key discovery.
- Recorded the new CLI behavior in `AGENTS.md` and updated the CLI MVP scope doc.

## Verification

- `cargo fmt --all` -> success
- `cargo clippy -p modalrs-cli -- -D warnings` -> success (`Finished 'dev' profile ... in 3.12s`)
- `cargo test -p modalrs-cli` -> success (`9 passed; 0 failed`)
- `cargo build -p modalrs-cli --release` -> success (`Finished 'release' profile ... in 14.80s`)
- `cargo clippy -p modal-rs -- -D warnings` -> success
- `cargo test -p modal-rs` -> success (`185 passed; 0 failed`; doc-tests `6 passed`)
- `cargo build -p modal-rs --release` -> success

## Remaining Risk

The new CLI path was not exercised against a live Modal sandbox in this turn, so runtime behavior against a real sandbox image still depends on that image exposing port `22` and containing the required `sshd` binaries.
