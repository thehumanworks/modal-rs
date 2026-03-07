You are working in `/Users/mish/sandboxes/modal-rs`. Follow every applicable `AGENTS.md` instruction in the repo.

Pick up this specific execution plan and complete it in this run:

- Plan file: `docs/exec-plans/todo/queues-and-proxies.md`
- Plan title: `Queues And Proxies Parity`
- Goal: close the queue/proxy control-plane gap in the Rust SDK with typed, user-facing APIs that match the crate’s existing object-service patterns.

Objectives:

1. Move this exact plan from `docs/exec-plans/todo` to `docs/exec-plans/active` immediately when you pick it up.
2. Read the full plan and all plausibly affected files before editing. Start with:
   - `crates/modal-rs/src/api.proto`
   - `crates/modal-rs/src/client.rs`
   - `crates/modal-rs/src/lib.rs`
   - `crates/modal-rs/src/dict.rs`
   - `crates/modal-rs/src/secret.rs`
   - `docs/product-specs/modal-rs-surface.md`
3. Create `queue.rs` and `proxy.rs` only after confirming the exact service shape from the proto and nearby object-service modules.
4. Keep the ExecPlan as a living document: update `Progress`, `Surprises & Discoveries`, `Decision Log`, `Outcomes & Retrospective`, and artifacts as work proceeds.
5. Keep changes scoped to this plan. Do not revert or absorb unrelated dirty files already present in the worktree.
6. Run the required quality gates after implementation:
   - `cargo fmt --all`
   - `cargo clippy -p modal-rs -- -D warnings`
   - `cargo test -p modal-rs`
   - `cargo build -p modal-rs --release`
7. Update `docs/product-specs/modal-rs-surface.md`, architecture/docs, and `AGENTS.md` if the public API or durable repo knowledge changes.
8. When the plan is fully implemented and verified, move it from `docs/exec-plans/active` to `docs/exec-plans/completed` before you finish.
9. Do not commit or push unless explicitly asked.

Important constraints:

- Diagnose from direct evidence before fixing anything.
- Implement only the minimal surface needed for the confirmed queue/proxy scope.
- Prefer typed Rust-facing APIs over exposing raw generated protobuf request/response types.
- Preserve existing service-namespace patterns unless the code or proto evidence forces a different choice.
- If proxy lifecycle/admin RPCs should stay unexposed for product reasons, document that decision explicitly in the plan and surface docs instead of guessing.
- If queue serialization needs a helper, keep it narrow to queue behavior rather than changing global pickle semantics without evidence.

Success criteria:

- `queues-and-proxies.md` no longer exists in `docs/exec-plans/todo` or `docs/exec-plans/active`.
- `queues-and-proxies.md` exists in `docs/exec-plans/completed` with updated `Progress`/`Decision Log`/`Outcomes`.
- `ModalClient` exposes queue and proxy namespaces with typed Rust wrappers, and any intentional omissions are documented.
- All required quality gates pass.

Final response format:

- Current state
- Deviations vs docs
- Migration candidates/steps
- Verification checklist

Use clickable file references in the response.
