# modalrs shell PTY Performance

## Goal

Reduce perceived input lag in `modalrs shell` by batching stdin writes and minimizing per-keystroke
Task Command Router RPCs.

## Behavior

- For interactive PTY sessions, stdin bytes are buffered and flushed in small batches.
- Flush occurs when either:
  - the buffer reaches the configured size threshold, or
  - a short timer elapses since the first buffered byte.
- Output streaming remains unchanged (stdout/stderr are forwarded as received).

## Defaults

- Batch size: 4096 bytes.
- Flush delay: 3 ms.

## Test Cases

### Correctness

1) **Batcher threshold flush**
   - Push below threshold: no flush.
   - Push at/above threshold: flush and preserve order.

2) **Order preservation**
   - Multiple pushes yield concatenated output in order.

3) **TTY gating**
   - `modalrs shell` requires a TTY for PTY sessions and exits with a clear message otherwise.

### Performance Benchmarks

1) **Local microbench (offline)**
   - Simulate 1,000,000 single-byte pushes into the batcher.
   - Record total flush count and elapsed time.
   - Ensure flush count aligns with expected batching behavior.

2) **Optional integration benchmark (ignored)**
   - Open a real sandbox PTY shell.
   - Send N bytes, measure round-trip echo latency (p50/p95).
   - Compare results to baseline if available.

## Acceptance Criteria

- Batching reduces stdin write calls by >90% for single-byte inputs.
- No regressions in shell correctness (exit status and ordering).
