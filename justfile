set shell := ["bash", "-eu", "-o", "pipefail", "-c"]

default:
    @just --list

fmt:
    cargo fmt --all

fmt-check:
    cargo fmt --all -- --check

harness:
    python3 scripts/validate-agent-harness.py

test:
    cargo test -p modalrs-cli
    cargo test -p modal-rs

clippy:
    cargo clippy -p modalrs-cli -- -D warnings
    cargo clippy -p modal-rs -- -D warnings

build:
    cargo build -p modalrs-cli --release
    cargo build -p modal-rs --release

verify:
    just harness
    just fmt-check
    just clippy
    just test
    just build

pre-commit:
    just harness
    just fmt-check
    just clippy
    just test

integration-ssh app:
    MODALRS_CLI_SSH_TEST_APP='{{app}}' cargo test -p modalrs-cli --test sandbox_ssh_live sandbox_ssh_subcommand_starts_tunnel_and_cleans_up -- --ignored --nocapture

install-hooks:
    git config core.hooksPath .githooks
