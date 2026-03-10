SHELL := bash
.SHELLFLAGS := -eu -o pipefail -c
.DEFAULT_GOAL := help

.PHONY: help fmt fmt-check harness test clippy build verify pre-commit integration install-hooks

help:
	@printf '%s\n' \
		'Available targets:' \
		'  make fmt' \
		'  make fmt-check' \
		'  make harness' \
		'  make test' \
		'  make clippy' \
		'  make build' \
		'  make verify' \
		'  make pre-commit' \
		'  make integration APP=<existing-app-name>' \
		'  make install-hooks'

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

verify: harness fmt-check clippy test build

pre-commit: harness fmt-check clippy test

integration:
	@: "$${APP:?usage: make integration APP=<existing-app-name>}"
	MODALRS_CLI_SSH_TEST_APP='$(APP)' cargo test -p modalrs-cli --tests -- --ignored --nocapture

install-hooks:
	git config core.hooksPath .githooks
