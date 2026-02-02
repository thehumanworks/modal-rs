# Task Queue for codex-loop.sh

- [x] MODALRS-BASE-CLI: Build CLI spine with modal-compatible subcommands + help output.
- [x] MODALRS-CONFIG: Implement config/env resolution and profile handling for modalrs.
- [ ] MODALRS-APP-LIFECYCLE: Implement deploy/serve/run/app commands per specs.
- [ ] MODALRS-RUNTIME: Implement shell/launch/container commands per specs.
- [~] MODALRS-STORAGE: Implement dict/queue/secret/volume commands per specs. (secret/volume done; dict/queue need SDK work)
- [~] MODALRS-SANDBOX-EXT: Implement sandbox create/terminate/exec + volume sync. (list/logs/wait need SDK work)
- [ ] MODALRS-SANDBOX-FS: Add sandbox filesystem commands (ls/mkdir/rm/get/put/cp) backed by ContainerFilesystemExec (no Volume required).
- [x] MODALRS-TUI-FOUNDATION: Ratatui scaffolding + event loop per modalctl/TASKS.md.
- [x] MODALRS-TESTS: Add CLI parsing + JSON output tests; add ignored integration tests.
