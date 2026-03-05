# Quality Score

Baseline quality snapshot for `modal-rs` as of 2026-03-05.

| Domain | Score (1-5) | Notes |
|---|---:|---|
| Build/test hygiene | 4 | Standard fmt/clippy/test/release-build gates are documented and runnable. |
| API documentation coverage | 3 | Core crate docs exist; repository-level docs were recently reorganized. |
| Architectural legibility | 4 | Module boundaries are clear; ADRs document major decisions. |
| Spec traceability | 3 | Product spec index exists; deeper per-feature specs should be added over time. |
| Drift resistance | 3 | Docs are now centralized; recurring doc-gardening workflow still needs automation. |

Target: maintain all domains at 4+ with each significant feature release.
