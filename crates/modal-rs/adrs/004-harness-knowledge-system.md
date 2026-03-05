# ADR-004: Repository Knowledge System for Agent-First Development

**Status:** Accepted  
**Date:** 2026-03-05

## Context

The repository grew with ad-hoc documentation and stale path references (`tasks/`, root-level
`adrs/`) that no longer reflected the actual workspace. To support higher-throughput, agent-first
development, knowledge must be discoverable, structured, and versioned inside the repository.

## Decision

Adopt a `docs/` directory at repository root as the system of record for repository knowledge:

```text
docs/
├── README.md
├── architecture/ARCHITECTURE.md
├── design-docs/
├── product-specs/
├── references/
├── quality/QUALITY_SCORE.md
└── exec-plans/
    ├── active/
    ├── completed/
    └── tech-debt-tracker.md
```

Additionally:

1. Keep `AGENTS.md` as a map to deeper docs, not an encyclopedia.
2. Track parity/spec changes in `docs/product-specs/`.
3. Track long-running implementation work and cleanup in `docs/exec-plans/`.
4. Keep historical architecture decisions in `crates/modal-rs/adrs/`.

## Consequences

- Agents can progressively discover context from a stable docs entrypoint.
- Documentation drift is easier to detect and repair because ownership and location are explicit.
- Core instructions become easier to maintain as references instead of duplicated prose.
