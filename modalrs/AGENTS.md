# modalrs - Agent Instructions

## Web UI Design System

### Design Philosophy
Modern terminal-inspired aesthetic inspired by Warp, Fig, and iTerm2. Dark theme with glass/blur effects, subtle gradients, and smooth animations.

### Color Palette
```css
/* Terminal backgrounds */
terminal-bg: #0a0e14      /* Deepest background */
terminal-surface: #0d1117  /* Panel backgrounds */
terminal-elevated: #161b22 /* Elevated elements */
terminal-border: #21262d   /* Borders */
terminal-muted: #30363d    /* Muted elements */
terminal-subtle: #484f58   /* Subtle text */
terminal-text: #c9d1d9     /* Primary text */
terminal-bright: #f0f6fc   /* Bright/emphasis text */

/* Accent colors */
accent-primary: #58a6ff    /* Primary blue */
accent-secondary: #7ee787  /* Green (connected) */
accent-warning: #d29922    /* Yellow (connecting) */
accent-error: #f85149      /* Red (error/disconnected) */
accent-purple: #a371f7     /* Purple accent */
accent-pink: #f778ba       /* Pink accent */
```

### Typography
- **Sans-serif**: Inter (UI text, headers)
- **Monospace**: JetBrains Mono (terminal, code, IDs)

### Animation Library
Using `motion/react` (successor to framer-motion) for:
- Page transitions (fade, slide)
- Hover/tap micro-interactions
- Status indicator pulses
- Modal enter/exit animations

### Component Patterns
- Glass panels: `backdrop-blur-md` + semi-transparent backgrounds
- Status dots: Glowing indicators with `box-shadow: 0 0 6px currentColor`
- Buttons: Scale on hover/tap, subtle transitions
- Inputs: Monospace font, accent border on focus

---

## Project Overview

modalrs is a Rust CLI for [Modal.com](https://modal.com) that provides both command-line and interactive interfaces for managing Modal resources. It extends the official `modal` CLI with additional developer-focused features.

### Architecture

```
modalrs/
├── src/
│   ├── main.rs          # Entry point, command dispatch
│   ├── cli.rs           # CLI argument definitions (clap)
│   ├── cli_tests.rs     # CLI parsing tests
│   ├── commands/        # Command implementations
│   │   ├── mod.rs       # Common utilities (env resolution)
│   │   ├── helpers.rs   # Shared helpers (confirm, file collection)
│   │   ├── sandbox.rs   # Sandbox management
│   │   ├── shell.rs     # Interactive PTY shell
│   │   ├── volume.rs    # Volume operations
│   │   ├── secret.rs    # Secret management
│   │   ├── web.rs       # Web server command
│   │   └── ...          # Other commands
│   ├── tui/             # Terminal UI (ratatui)
│   │   ├── mod.rs       # TUI entry point
│   │   ├── app.rs       # Application state
│   │   ├── ui.rs        # Rendering
│   │   ├── event.rs     # Input handling
│   │   └── backend.rs   # Async data fetching
│   └── web/             # Web UI server (axum)
│       ├── mod.rs       # Module exports
│       ├── server.rs    # HTTP server setup
│       ├── state.rs     # Shared state
│       ├── auth.rs      # Token authentication
│       ├── error.rs     # Error handling
│       ├── routes/      # API endpoints
│       │   ├── mod.rs   # Static files
│       │   ├── auth.rs  # Auth validation
│       │   └── sandboxes.rs # Sandbox API
│       └── ws/          # WebSocket handlers
│           └── shell.rs # PTY shell over WS
└── web/                 # Frontend (React + TypeScript)
    ├── src/
    │   ├── App.tsx
    │   ├── components/
    │   └── stores/
    └── package.json
```

### Key Dependencies

- **modal-rs**: Core SDK for Modal API (sibling crate)
- **clap**: CLI argument parsing
- **ratatui**: Terminal UI framework
- **axum**: Web server framework
- **tokio**: Async runtime
- **crossterm**: Terminal manipulation

## Development Workflow

### Build Commands

```bash
# Build modalrs
cargo build -p modalrs

# Build release
cargo build -p modalrs --release

# Build frontend
cd modalrs/web && npm install && npm run build
```

### Test Commands

```bash
# Run all tests
cargo test -p modalrs

# Run specific test
cargo test -p modalrs parse_sandbox_create

# List available tests
cargo test -p modalrs -- --list

# Run ignored benchmarks
cargo test -p modalrs -- --ignored bench_batcher_throughput
```

### Lint Commands

```bash
# Format code
cargo fmt --all

# Check formatting
cargo fmt --all --check

# Run clippy
cargo clippy -p modalrs -- -D warnings

# Fix clippy suggestions
cargo clippy -p modalrs --fix

# Frontend lint
cd modalrs/web && npm run lint
```

### Full Quality Check

```bash
# Run this before committing
cargo fmt --all && cargo clippy -p modalrs -- -D warnings && cargo test -p modalrs
```

## Testing Requirements

### Test Structure

Tests are organized by module:

1. **CLI Tests** (`src/cli_tests.rs`): Parse validation for all commands
2. **Command Tests**: Unit tests within command modules
3. **TUI Tests** (`src/tui/app.rs`): State machine and interaction tests
4. **Helper Tests** (`src/commands/helpers.rs`): Utility function tests

### Coverage Priorities

1. **High Priority** (must have):
   - CLI argument parsing (covered)
   - Core command logic
   - TUI state transitions (partially covered)
   - Error handling paths

2. **Medium Priority**:
   - Web route handlers
   - WebSocket protocol
   - Edge cases in file operations

3. **Low Priority**:
   - Integration tests (require Modal credentials)
   - Performance benchmarks

### Test Guidelines

- Keep tests deterministic and offline when possible
- Gate integration tests behind `#[ignore]` or feature flags
- Use `#[tokio::test]` for async tests
- Test error cases, not just happy paths
- Mock external dependencies when feasible

## Coding Standards

### Rust Best Practices

1. **Error Handling**:
   - Use `anyhow::Result` for command functions
   - Use `bail!` for early returns with context
   - Chain errors with `.context()`

2. **Async Code**:
   - Use `tokio` for async runtime
   - Avoid blocking in async contexts
   - Use channels for async communication

3. **CLI Design**:
   - Follow `modal` CLI conventions
   - Support `--json` for machine-readable output
   - Use `--yes`/`-y` to skip confirmations
   - Keep stdout machine-readable for scripting (IDs/JSON); gate ANSI styling on TTY and respect NO_COLOR.

4. **Module Organization**:
   - Keep modules focused and small
   - Use `mod.rs` for public exports only
   - Colocate tests with implementation

### TypeScript Standards (Frontend)

1. Use React functional components with hooks
2. State management via Zustand stores
3. TypeScript strict mode enabled
4. ESLint for code quality

## Performance Expectations

### CLI Commands

- Startup time: < 100ms
- Simple queries: < 2s (network-bound)
- File uploads: Parallel with configurable concurrency

### TUI

- Frame rate: 60fps during interaction
- Idle CPU: < 1%
- Event loop tick: 250ms

### Web Server

- API response: < 500ms
- WebSocket latency: < 50ms per message
- Static file serving: Cached

## CI/CD Expectations

### Pre-commit Checks

1. `cargo fmt --all --check`
2. `cargo clippy -p modalrs -- -D warnings`
3. `cargo test -p modalrs`

### CI Pipeline (Expected)

```yaml
# Example GitHub Actions
- cargo fmt --all --check
- cargo clippy -p modalrs -- -D warnings
- cargo test -p modalrs
- cargo build -p modalrs --release
```

## Test Coverage Status

### Well-Tested Modules

1. **CLI Parsing** (`src/cli_tests.rs`): 63 tests covering all commands
2. **TUI State** (`src/tui/app.rs`): 17 tests for state transitions
3. **Helpers** (`src/commands/helpers.rs`): 4 tests for confirmations and file collection
4. **Shell** (`src/commands/shell.rs`): 5 tests for batcher and exit handling
5. **Web State** (`src/web/state.rs`): 2 tests for session management
6. **Web Error** (`src/web/error.rs`): 3 tests for error handling

**Total: 91 tests (1 ignored benchmark)**

### Needs More Tests (Prioritized)

#### Critical

1. `src/web/routes/sandboxes.rs` - API handlers need response validation
2. `src/web/ws/shell.rs` - WebSocket protocol coverage
3. `src/commands/volume.rs` - File operation edge cases

#### Important

4. `src/tui/backend.rs` - Backend event handling
5. `src/web/routes/auth.rs` - Integration with auth validation

#### Nice to Have

6. `src/commands/secret.rs` - Value parsing edge cases
7. `src/commands/config.rs` - Profile switching logic
8. `src/tui/ui.rs` - Render snapshot tests

## Common Tasks

### Adding a New Command

1. Add args struct in `src/commands/{name}.rs`
2. Add subcommand to `Commands` enum in `src/cli.rs`
3. Add dispatch in `src/main.rs`
4. Add CLI parsing tests in `src/cli_tests.rs`
5. Implement command logic

### Adding a Web Route

1. Add handler in `src/web/routes/`
2. Register route in `src/web/server.rs`
3. Add request/response types with Serde
4. Add tests for handler

### Adding TUI Feature

1. Add state to `App` struct
2. Add event to `BackendEvent`
3. Add command to `AppCommand`
4. Handle in `apply_event` and `handle_key`
5. Add tests for state transitions

## Sandbox Upload Notes

- `sandbox create --upload-cwd` respects `.gitignore`/global gitignore rules but does **not** exclude `.git`; only `target` is skipped by default. If no volume is mounted at `--workdir`, files are uploaded directly to the sandbox filesystem.
- If the local checkout uses a linked `.git` file (git worktree/submodule style), materialize the linked gitdir so the sandbox has a standalone `.git` directory and `git status` works after upload.

## Web UI Notes

- `modalrs web` serves embedded assets from `web/dist` when `--frontend-dir` is not provided (used for installed CLI builds).
- `/api/auth/local-config` returns credentials from `~/.modal.toml` only for loopback client connections.

## Troubleshooting

### Build Issues

- **protobuf errors**: Ensure `protoc` is on PATH
- **linking errors**: Check system dependencies

### Test Failures

- **network tests**: May fail without credentials
- **timing tests**: May be flaky, use `#[ignore]`

### SSH Access

- **SSH auth failures**: `modalrs sandbox create --ssh-ready` and `--ssh` install `authorized_keys`
  from `--pub-key-source` (local path or https URL). `modalrs sandbox ssh` waits for tunnel info
  and can (re)install keys or restart sshd when `--pub-key-source` is provided. Paths resolve on
  the machine running the CLI, so use an https URL when running inside Modal or other remote
  environments.

### Clippy Warnings

All clippy warnings with `-D warnings` are currently resolved.

## References

- Parent AGENTS.md: `../AGENTS.md`
- Task tracking: `TASKS.md`
- CLI parity specs: `../specs/`
- Modal API docs: https://modal.com/docs
- Research notes:
  - `../.agents/research/cli-styling-research.md`
  - `../.agents/research/alias-storage.md`

---

## Ghostty WASM Integration Research (2026-02-02)

### Overview

Ghostty provides two main library components:
1. **libghostty** - Full terminal emulator embedding library (used by macOS app)
2. **libghostty-vt** - Lightweight VT parsing/state library (WASM-compatible)

### Key Finding: libghostty-vt is NOT a Full Terminal Renderer

The WASM-compatible `libghostty-vt` library provides **parsing utilities only**:
- SGR (Select Graphic Rendition) sequence parsing for text styling
- Key encoding for terminal escape sequences (Kitty protocol support)
- OSC (Operating System Command) parsing
- Paste safety validation
- Terminal state management (Screen, PageList, Terminal types)

**It does NOT provide**:
- A rendering engine for browser/WebGL
- Canvas/DOM rendering
- Font handling for WASM targets
- The complete terminal display pipeline

### Architecture Details

```
vendor/ghostty/
├── src/
│   ├── lib_vt.zig          # libghostty-vt public API
│   ├── main_wasm.zig       # WASM entry point (incomplete)
│   ├── renderer/
│   │   ├── WebGL.zig       # STUB - empty implementation
│   │   ├── Metal.zig       # macOS renderer
│   │   └── OpenGL.zig      # Linux renderer
│   └── terminal/
│       ├── Terminal.zig    # 408KB - full terminal state machine
│       ├── Screen.zig      # Screen buffer management
│       ├── PageList.zig    # Scrollback handling
│       └── Parser.zig      # VT sequence parser
├── example/
│   ├── wasm-sgr/           # SGR parsing demo
│   └── wasm-key-encode/    # Key encoding demo
└── include/ghostty/
    └── vt/                 # C API headers for libghostty-vt
```

### Build Commands

```bash
# Build libghostty-vt for WASM
cd vendor/ghostty
zig build lib-vt -Dtarget=wasm32-freestanding -Doptimize=ReleaseSmall
# Output: zig-out/bin/ghostty-vt.wasm

# Run tests
zig build test-lib-vt
```

### What libghostty-vt Provides (via WASM)

From `include/ghostty/vt/`:
- **key.h**: Key event encoding to terminal sequences
- **sgr.h**: Text style attribute parsing (colors, underlines, etc.)
- **osc.h**: Operating system command parsing
- **paste.h**: Paste safety validation
- **wasm.h**: WASM memory allocation helpers

### What's Missing for Browser Terminal

1. **Rendering**: `WebGL.zig` is an empty stub
2. **Font handling**: Requires native platform APIs (CoreText/FreeType)
3. **Display pipeline**: No cell-to-pixel rendering
4. **Canvas integration**: No browser canvas bindings

### Recommendation

**libghostty WASM cannot replace XTerm.js** as a drop-in terminal renderer.

Options:
1. **Keep XTerm.js for rendering** - Use libghostty-vt only for enhanced parsing if needed
2. **Build custom renderer** - Use libghostty-vt for terminal state, write custom WebGL/Canvas renderer
3. **Wait for upstream** - Ghostty roadmap shows WebGL renderer as future work

### Useful APIs from libghostty-vt

If we want to use partial functionality:
- Key encoding with Kitty keyboard protocol support
- Accurate SGR parsing for syntax highlighting
- Terminal state management (could sync with XTerm.js)
- OSC handling for title/clipboard integration

### Example: Key Encoding Integration

```javascript
// Load WASM module
const response = await fetch('/ghostty-vt.wasm');
const wasm = await WebAssembly.instantiate(await response.arrayBuffer());

// Create key encoder
const encoderPtr = wasm.exports.ghostty_key_encoder_new(0, ptrPtr);

// Encode keyboard event to terminal sequence
const encoded = wasm.exports.ghostty_key_encoder_encode(
  encoderPtr, keyEventPtr, bufPtr, bufLen, writtenPtr
);
```

### Terminal Rendering State (for reference)

The full terminal state types in `src/terminal/`:
- `Terminal` - Main state machine
- `Screen` - Current display buffer
- `PageList` - Scrollback pages
- `Style` - Cell styling
- `Parser` - VT sequence parser

These could theoretically be used to maintain authoritative terminal state while rendering with a different frontend.

---

## Terminal Performance Optimizations (2026-02-02)

### Implemented: Lazy WebSocket Connection

**File**: `web/src/components/Terminal.tsx`

**Problem**: WebSocket connections were established immediately when a terminal tab was created, even if the tab wasn't visible. This wasted resources when users opened multiple tabs but only interacted with one.

**Solution**: Defer WebSocket connection until the tab becomes visible for the first time.

**Changes**:
1. Added `wsConnectedOnceRef` to track if connection has been established
2. Extracted `connectWebSocket` as a separate callback
3. Terminal UI initializes immediately (good UX - shows "Connecting..." message)
4. WebSocket connects only when `visible` becomes true for the first time
5. Subsequent visibility changes don't reconnect (connection persists)

**Benefits**:
- Reduced server load for unused tabs
- Fewer Modal API calls
- Lower memory usage
- Better initial page load performance

### Existing Optimizations (Already in Place)

1. **WebGL Renderer**: 5-9x rendering performance boost
2. **RAF Batching**: Terminal output batched via requestAnimationFrame
3. **Binary Frames**: Efficient WebSocket data transfer
4. **8ms Coalescing**: Backend batches output at ~120fps
5. **Debounced Resize**: 100ms debounce prevents layout thrashing

### Implemented: Modal Client Connection Pooling

**Files**:
- `src/web/state.rs` - Added `CachedModalClient` and `get_or_create_modal_client()`
- `src/web/ws/shell.rs` - Updated to use pooled client

**Problem**: Each WebSocket connection created a new `ModalClient`, which involves TLS handshake and gRPC channel setup overhead.

**Solution**: Cache `ModalClient` instances in `AppState` keyed by credential hash.

**Changes**:
1. Added `CachedModalClient` struct with client and `last_used` timestamp
2. Added `modal_clients: RwLock<HashMap<u64, CachedModalClient>>` to `AppState`
3. `get_or_create_modal_client()` checks cache, creates client if needed
4. Double-checked locking pattern for concurrent safety
5. `cleanup_stale_clients()` method for cache maintenance

**Benefits**:
- Eliminates connection overhead for subsequent WebSocket connections
- `ModalClient` is `Clone` (wraps tonic `Channel` - cheap to clone)
- Reduces API latency for multi-tab scenarios

### Not Implemented (Modal API Limitations)

**PTY Resize**: The Modal API sets PTY window size only at exec start time (`winsz_rows`, `winsz_cols` in `SandboxPtyInfo`). There's no runtime resize RPC in the protobuf. Updated `shell.rs:244` with documentation explaining this limitation.

### Future Opportunities

1. **Adaptive Buffering**: Dynamic buffer sizing based on throughput
2. **WebSocket Reconnection**: Exponential backoff for network issues
3. **Tab State Persistence**: Preserve terminal buffer across page reloads
4. **Stale Client Cleanup**: Periodic task to call `cleanup_stale_clients()`
