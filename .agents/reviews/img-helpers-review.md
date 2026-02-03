# Review: agent image helpers

Branch: `origin/feat/img-helpers`
Date: 2026-02-03

## Findings

1. **PATH env used `$PATH` expansion in `Image::env`**
   - **Impact**: `Image::env` shell-quotes values; `$PATH` would remain literal and PATH would be incorrect in built images.
   - **Fix**: Added an explicit `DEFAULT_PATH` constant and used it in `DEFAULT_ENV` and opencode PATH augmentation.

2. **Opencode install assumes `bash` exists**
   - **Impact**: `python:3.12-slim-bookworm` may not include `bash`; `bash -lc` would fail the build.
   - **Fix**: Added `bash` to `DEFAULT_APT_PACKAGES`.

3. **Stored image IDs not validated**
   - **Impact**: `get_*_image` and `ensure_base_image_id` returned IDs from the dict without verifying the image still exists, leading to later failures with unclear errors.
   - **Fix**: Added validation via `client.image().from_id` and fallback rebuild on NotFound.

4. **Runtime commands created excess layers**
   - **Impact**: `with_language_runtimes` called `run_commands` per command, increasing layers and build time.
   - **Fix**: Batch per runtime with a single `run_commands` call.

## Notes

- README and CLI help already cover agent image usage.
- ROADMAP entry `IMG-008` is present and accurate.
