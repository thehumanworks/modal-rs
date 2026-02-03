# Review: sandbox volume upload cwd

Branch: `origin/fix/sandbox-upload-cwd`
Date: 2026-02-03

## Findings

1. **Leading slash stripped from remote base paths**
   - **Impact**: `collect_upload_files_with_options` normalized the base remote path by trimming both leading and trailing slashes, which would change absolute destinations (e.g., `/workdir`) to relative paths. This could upload to the wrong location for `modalrs volume put` and `sandbox create --upload-cwd` when an absolute base is intended.
   - **Fix**: Preserve a single leading `/` and special-case `/` as the base. Updated normalization and remote path construction.

2. **Exclude list matched files as well as directories**
   - **Impact**: Any file named `target` or `.git` anywhere in the tree would be skipped, not just directories. That was too aggressive for file uploads.
   - **Fix**: Exclude by name only when the entry is a directory.

3. **Missing tests for base-remote normalization**
   - **Impact**: Core behavior around absolute paths and Windows-style separators lacked unit coverage, making regressions likely.
   - **Fix**: Added tests covering leading-slash preservation, root (`/`) handling, and `\\workdir\\` normalization, plus coverage for file-named `target`.

## Notes

- Updated `--upload-cwd` help text to mention `.git`/`target` exclusions.
- README already documents the exclusion behavior.
