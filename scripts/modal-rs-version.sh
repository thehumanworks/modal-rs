#!/usr/bin/env bash
set -euo pipefail

ref="${1:-WORKTREE}"

if [ "$ref" = "WORKTREE" ]; then
  manifest_contents="$(cat crates/modal-rs/Cargo.toml)"
else
  manifest_contents="$(git show "${ref}:crates/modal-rs/Cargo.toml")"
fi

version="$(
  printf '%s\n' "$manifest_contents" \
    | awk -F'"' '/^version = "/ { print $2; exit }'
)"

if [ -z "$version" ]; then
  echo "Could not read modal-rs version from crates/modal-rs/Cargo.toml" >&2
  exit 1
fi

printf '%s\n' "$version"
