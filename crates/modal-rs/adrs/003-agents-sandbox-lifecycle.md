# ADR-003: Agents Sandbox Lifecycle Defaults

**Status:** Accepted  
**Date:** 2026-02-19

## Context

`crates/agents` provisions long-lived workdir volumes and optionally bootstraps a repository clone.
Three lifecycle gaps existed:

1. `agents down` terminated sandboxes but had no workdir volume cleanup path.
2. `agents up --repo` required a full clone URL instead of a simpler `<owner>/<repo>` input.
3. `agents up` blocked on synchronous repository cloning, delaying command completion.

## Decision

1. `agents up --repo` now accepts GitHub slugs in `<owner>/<repo>` form.
   - The CLI derives `https://github.com/<owner>/<repo>.git` internally.
   - Sandbox bootstrap also receives `AGENTS_REPO_SLUG` so clone commands can use `gh repo clone`.

2. Repository bootstrap on `agents up` is now detached and asynchronous.
   - The CLI launches a background script in the sandbox and returns immediately.
   - `up` prints bootstrap metadata (`run_id`, `pid`, log path, status path) so callers can inspect progress.

3. Volume deletion on `agents down` is explicit opt-in.
   - New flag: `--delete-workdir-volume`.
   - For `--all`, the CLI attempts to delete deduplicated managed workdir volumes based on sandbox names.
   - For `--sandbox-id`, the CLI deletes the matching managed volume only when no other running sandbox is using that same name.
   - Managed cleanup is constrained to default generated workdir names (`agent-<uuid>`) plus an ownership marker check (`app/environment + managed mode`) to reduce accidental deletion of shared/user-managed volumes.
   - Default behavior remains non-destructive (terminate sandbox only).

## Consequences

- `agents up` returns sandbox details quickly without waiting for clone completion.
- Callers can provide shorter repo inputs and avoid URL formatting errors.
- Volume cleanup is available with safety guardrails; explicitly named/shared/unowned volumes may be skipped and require manual cleanup.
