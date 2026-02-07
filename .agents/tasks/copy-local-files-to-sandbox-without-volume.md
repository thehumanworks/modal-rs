# Feature Request: Copy Local Files to Sandbox Without Volume

## Overview

Enable users to copy local files and directories (respecting `.gitignore` specifications) directly to the sandbox filesystem when **no volume is provided**. Currently, the `--upload-cwd` flag only works when a volume is mounted at the workdir. This feature request extends that functionality to work without requiring any volume, using the sandbox filesystem API (`SandboxFilesystem`) directly.

## Current Behavior

When a user runs:
```bash
modalrs sandbox create --upload-cwd
```

Without specifying a `--volume`, the following happens:

1. The sandbox is created successfully
2. A warning is printed: `Warning: --upload-cwd specified but no volume mounted at workdir '/workdir'. Skipping upload.`
3. **No files are copied** to the sandbox

This is implemented in `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/commands/sandbox.rs:550-576`:
```rust
if upload_cwd {
    if let Some((volume, vol_name)) = upload_volume {
        // ... upload to volume ...
    } else {
        eprintln!(
            "Warning: --upload-cwd specified but no volume mounted at workdir '{}'. Skipping upload.",
            workdir
        );
    }
}
```

The `--upload-cwd` flag **requires** a volume to be mounted at the workdir path for file upload to occur.

## Desired Behavior

When a user runs:
```bash
modalrs sandbox create --upload-cwd
```

Without specifying a `--volume`, the following should happen:

1. Sandbox is created successfully
2. Files from the current working directory are collected (respecting `.gitignore`)
3. Files are uploaded **directly to the sandbox filesystem** using the `SandboxFilesystem` API
4. Files are placed at the specified `--workdir` path (default: `/workdir`)
5. Success message is printed: `Uploaded current directory to sandbox at '/workdir'`

### Usage Examples

```bash
# Upload local files without volume (NEW behavior)
modalrs sandbox create --upload-cwd

# Upload local files with volume (existing behavior, unchanged)
modalrs sandbox create --upload-cwd --volume myvolume

# Upload to custom workdir without volume
modalrs sandbox create --upload-cwd --workdir /app

# Combine with other options
modalrs sandbox create --upload-cwd --ssh-ready -k ~/.ssh/id_ed25519.pub
```

## Implementation Details

### 1. Code Locations

#### CLI Command Definitions
- **File**: `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/commands/sandbox.rs`
- **Struct**: `SandboxCommands::Create` (lines 45-102)
- **Handler**: `handle_sandbox_create()` (lines 400-629)
- **Relevant flags**: `--upload-cwd`, `--workdir`, `--volume`, `--put-concurrency`

#### File Collection Logic (Already Exists)
- **File**: `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/commands/helpers.rs`
- **Function**: `collect_upload_files_with_options()` (lines 75-157)
- **Type**: `UploadCollectOptions` (lines 49-69)
- **Constants**: `SANDBOX_UPLOAD_EXCLUDES = ["target"]` (sandbox.rs:34)

This function already:
- Uses the `ignore` crate's `WalkBuilder` for `.gitignore` support
- Supports global gitignore (`git_global(true)`)
- Supports `.git/info/exclude` (`git_exclude(true)`)
- Excludes specified directory names (e.g., `target`)
- Preserves Unix file permissions
- Normalizes paths to POSIX-style

#### Sandbox Filesystem API
- **File**: `/Users/mish/workspaces/experiments/modal-rs/crates/modal-rs/src/sandbox_filesystem.rs`
- **Type**: `SandboxFilesystem` (lines 27-126)
- **Type**: `SandboxFile` (lines 129-210)
- **Export**: `SandboxFilesystem` is exported in `/Users/mish/workspaces/experiments/modal-rs/crates/modal-rs/src/lib.rs`

Key methods:
```rust
impl SandboxFilesystem {
    pub async fn new(client: &mut ModalClient, sandbox: &Sandbox) -> Result<Self>;
    pub async fn open(&mut self, path: &str, mode: &str) -> Result<SandboxFile>;
    pub async fn ls(&mut self, path: &str) -> Result<Vec<String>>;
    pub async fn mkdir(&mut self, path: &str, parents: bool) -> Result<()>;
    pub async fn rm(&mut self, path: &str, recursive: bool) -> Result<()>;
}

impl SandboxFile {
    pub async fn read(&mut self, n: Option<u32>) -> Result<Vec<u8>>;
    pub async fn write(&mut self, data: &[u8]) -> Result<()>;
    pub async fn flush(&mut self) -> Result<()>;
    pub async fn close(&mut self) -> Result<()>;
    pub async fn seek(&mut self, offset: i32, whence: SeekWhence) -> Result<()>;
}
```

#### Volume Upload (Reference Implementation)
- **File**: `/Users/mish/workspaces/experiments/modal-rs/crates/modal-rs/src/volume.rs`
- **Function**: `Volume::upload()` (lines ~200-300)
- **Type**: `VolumeUploadFile` (used in helpers.rs)

The volume upload supports:
- Parallel upload with configurable concurrency (`put_concurrency`)
- Block-based streaming (8MB blocks)
- Overwrite mode
- Unix permission preservation

### 2. Proposed Changes

#### Step 1: Create Sandbox Filesystem Upload Helper

Add a new function in `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/commands/helpers.rs`:

```rust
use modal_rs::{SandboxFilesystem, VolumeUploadFile};

/// Upload files directly to a sandbox filesystem.
///
/// This function uploads files collected from the local filesystem to a running
/// sandbox using the `SandboxFilesystem` API. It creates necessary parent
/// directories and preserves file permissions where possible.
pub async fn upload_files_to_sandbox_filesystem(
    fs: &mut SandboxFilesystem,
    files: Vec<VolumeUploadFile>,
    base_path: &str,
    concurrency: usize,
) -> Result<usize> {
    use futures_util::stream::{self, StreamExt};

    if files.is_empty() {
        return Ok(0);
    }

    // Collect all unique parent directories that need to be created
    let mut dirs_to_create: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for file in &files {
        let full_path = if base_path.is_empty() || base_path == "/" {
            file.path.clone()
        } else {
            format!("{}/{}", base_path.trim_end_matches('/'), file.path.trim_start_matches('/'))
        };

        if let Some(parent) = std::path::Path::new(&full_path).parent() {
            let parent_str = parent.to_string_lossy().to_string();
            if !parent_str.is_empty() && parent_str != "/" {
                // Add all ancestor directories
                let mut current = parent_str.as_str();
                while !current.is_empty() && current != "/" {
                    dirs_to_create.insert(current.to_string());
                    current = std::path::Path::new(current)
                        .parent()
                        .map(|p| p.to_string_lossy())
                        .unwrap_or_default()
                        .as_ref();
                }
            }
        }
    }

    // Create directories in order (shortest paths first, ensuring parents exist)
    for dir in dirs_to_create {
        // mkdir with parents=true handles existing directories gracefully
        if let Err(e) = fs.mkdir(&dir, true).await {
            // Ignore "already exists" errors
            let err_str = format!("{:?}", e);
            if !err_str.contains("exists") && !err_str.contains("EEXIST") {
                return Err(e.into());
            }
        }
    }

    // Upload files with concurrency control
    let uploaded = std::sync::atomic::AtomicUsize::new(0);
    let errors: std::sync::Mutex<Vec<anyhow::Error>> = std::sync::Mutex::new(Vec::new());

    stream::iter(files.into_iter().map(|file| {
        let base_path = base_path.to_string();
        let uploaded = &uploaded;
        let errors = &errors;

        async move {
            let full_path = if base_path.is_empty() || base_path == "/" {
                file.path.clone()
            } else {
                format!("{}/{}", base_path.trim_end_matches('/'), file.path.trim_start_matches('/'))
            };

            // Note: SandboxFilesystem requires cloning for concurrent use
            // This is a limitation - consider using a connection pool or sequential upload
            // For now, we'll need to handle this differently

            // Open file for writing
            match fs.open(&full_path, "wb").await {
                Ok(mut sandbox_file) => {
                    if let Err(e) = sandbox_file.write(&file.data).await {
                        errors.lock().unwrap().push(e.into());
                        return;
                    }
                    if let Err(e) = sandbox_file.flush().await {
                        errors.lock().unwrap().push(e.into());
                        return;
                    }
                    if let Err(e) = sandbox_file.close().await {
                        errors.lock().unwrap().push(e.into());
                        return;
                    }
                    uploaded.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                Err(e) => {
                    errors.lock().unwrap().push(e.into());
                }
            }
        }
    }))
    .buffer_unordered(concurrency)
    .collect::<Vec<()>>()
    .await;

    let errors = errors.into_inner().unwrap();
    if !errors.is_empty() {
        // Return the first error (or aggregate them)
        return Err(errors.into_iter().next().unwrap());
    }

    Ok(uploaded.load(std::sync::atomic::Ordering::Relaxed))
}
```

**Note**: The `SandboxFilesystem` API is designed for sequential operations on a single connection. For concurrent uploads, you'll need to either:
1. Create multiple `SandboxFilesystem` instances (each has its own gRPC connection)
2. Use sequential uploads (simpler but slower)
3. Implement a connection pool

A simpler sequential implementation:

```rust
/// Upload files sequentially to a sandbox filesystem.
pub async fn upload_files_to_sandbox_filesystem_sequential(
    fs: &mut SandboxFilesystem,
    files: Vec<VolumeUploadFile>,
    base_path: &str,
) -> Result<usize> {
    if files.is_empty() {
        return Ok(0);
    }

    // Collect unique parent directories
    let mut dirs_to_create: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for file in &files {
        let full_path = build_full_path(base_path, &file.path);
        if let Some(parent) = std::path::Path::new(&full_path).parent() {
            let parent_str = parent.to_string_lossy().to_string();
            if !parent_str.is_empty() && parent_str != "/" {
                dirs_to_create.insert(parent_str);
            }
        }
    }

    // Create directories (sorted by length to ensure parents are created first)
    let mut sorted_dirs: Vec<_> = dirs_to_create.into_iter().collect();
    sorted_dirs.sort_by_key(|d| d.len());

    for dir in sorted_dirs {
        match fs.mkdir(&dir, true).await {
            Ok(_) => {}
            Err(e) => {
                // Ignore EEXIST errors
                if !format!("{:?}", e).to_lowercase().contains("exist") {
                    return Err(anyhow::anyhow!("Failed to create directory '{}': {:?}", dir, e));
                }
            }
        }
    }

    // Upload files sequentially
    let mut uploaded = 0;
    for file in files {
        let full_path = build_full_path(base_path, &file.path);

        let mut sandbox_file = fs.open(&full_path, "wb").await
            .with_context(|| format!("Failed to open '{}' for writing", full_path))?;

        sandbox_file.write(&file.data).await
            .with_context(|| format!("Failed to write to '{}'", full_path))?;

        sandbox_file.flush().await
            .with_context(|| format!("Failed to flush '{}'", full_path))?;

        sandbox_file.close().await
            .with_context(|| format!("Failed to close '{}'", full_path))?;

        uploaded += 1;
    }

    Ok(uploaded)
}

fn build_full_path(base_path: &str, file_path: &str) -> String {
    if base_path.is_empty() || base_path == "/" {
        if file_path.starts_with('/') {
            file_path.to_string()
        } else {
            format!("/{}", file_path)
        }
    } else {
        format!("{}/{}", base_path.trim_end_matches('/'), file_path.trim_start_matches('/'))
    }
}
```

#### Step 2: Modify `handle_sandbox_create()` in sandbox.rs

Update the upload logic in `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/commands/sandbox.rs` around lines 550-576:

```rust
if upload_cwd {
    let cwd = std::env::current_dir().context("resolve current working directory")?;
    let options = UploadCollectOptions::default()
        .with_exclude_names(SANDBOX_UPLOAD_EXCLUDES.iter().copied())
        .allow_empty(true);
    let files = collect_upload_files_with_options(&cwd, "", options).await?;

    if files.is_empty() {
        eprintln!("Warning: no files found to upload from {}", cwd.display());
    } else if let Some((volume, vol_name)) = upload_volume {
        // Existing behavior: Upload to volume
        client
            .volumes()
            .upload(
                &volume,
                files,
                VolumeUploadOptions::overwrite().with_put_concurrency(put_concurrency),
            )
            .await?;
        eprintln!("Uploaded {} files to volume '{}'", files.len(), vol_name);
    } else {
        // NEW behavior: Upload directly to sandbox filesystem
        // Note: We need to create the sandbox first, then upload
        // This requires restructuring the code slightly

        // The sandbox must be created before we can upload to it
        // We'll handle this after sandbox creation below
    }
}

// ... sandbox creation code ...

let sandbox = client
    .sandboxes()
    .create(&app, &image, sandbox_options)
    .await?;

println!("{}", sandbox.id());

// NEW: Handle upload-cwd when no volume is mounted
if upload_cwd && upload_volume.is_none() {
    let cwd = std::env::current_dir().context("resolve current working directory")?;
    let options = UploadCollectOptions::default()
        .with_exclude_names(SANDBOX_UPLOAD_EXCLUDES.iter().copied())
        .allow_empty(true);
    let files = collect_upload_files_with_options(&cwd, "", options).await?;

    if files.is_empty() {
        eprintln!("Warning: no files found to upload from {}", cwd.display());
    } else {
        let mut fs = SandboxFilesystem::new(&mut client, &sandbox).await?;
        let uploaded = upload_files_to_sandbox_filesystem_sequential(&mut fs, files, &workdir).await?;
        eprintln!("Uploaded {} files to sandbox at '{}'", uploaded, workdir);
    }
}
```

#### Step 3: Update Imports

In `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/commands/sandbox.rs`, add:

```rust
use crate::commands::helpers::upload_files_to_sandbox_filesystem_sequential;
```

In `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/commands/helpers.rs`, add:

```rust
use anyhow::Context;
use modal_rs::SandboxFilesystem;
```

### 3. Alternative Implementation: Parallel Upload

For better performance with many files, consider creating multiple `SandboxFilesystem` instances:

```rust
pub async fn upload_files_to_sandbox_filesystem_parallel(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    files: Vec<VolumeUploadFile>,
    base_path: &str,
    concurrency: usize,
) -> Result<usize> {
    use futures_util::stream::{self, StreamExt};

    if files.is_empty() {
        return Ok(0);
    }

    // First, create all directories using a single connection
    let mut fs = SandboxFilesystem::new(client, sandbox).await?;
    let dirs = collect_parent_dirs(&files, base_path);
    for dir in dirs {
        let _ = fs.mkdir(&dir, true).await; // Ignore exists errors
    }
    drop(fs);

    // Then upload files in parallel using multiple connections
    let uploaded = std::sync::atomic::AtomicUsize::new(0);
    let client_clone = client.clone(); // ModalClient is Clone
    let sandbox_id = sandbox.id().to_string();

    stream::iter(files.into_iter().map(|file| {
        let mut client = client_clone.clone();
        let sandbox_id = sandbox_id.clone();
        let base_path = base_path.to_string();
        let uploaded = &uploaded;

        async move {
            // Create a new filesystem connection for this upload
            let sandbox = client.sandboxes().get(&sandbox_id).await?;
            let mut fs = SandboxFilesystem::new(&mut client, &sandbox).await?;

            let full_path = build_full_path(&base_path, &file.path);
            let mut sandbox_file = fs.open(&full_path, "wb").await?;
            sandbox_file.write(&file.data).await?;
            sandbox_file.flush().await?;
            sandbox_file.close().await?;

            uploaded.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Ok::<_, anyhow::Error>(())
        }
    }))
    .buffer_unordered(concurrency)
    .collect::<Vec<_>>()
    .await;

    Ok(uploaded.load(std::sync::atomic::Ordering::Relaxed))
}
```

### 4. Large File Handling

For large files, implement chunked writes similar to the volume upload:

```rust
const SANDBOX_FS_CHUNK_SIZE: usize = 16 * 1024 * 1024; // 16MB chunks (defined in sandbox.rs:33)

async fn write_file_chunked(
    sandbox_file: &mut SandboxFile,
    data: &[u8],
) -> Result<()> {
    for chunk in data.chunks(SANDBOX_FS_CHUNK_SIZE) {
        sandbox_file.write(chunk).await?;
    }
    Ok(())
}
```

### 5. Configuration Constants

Add or use existing constants in `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/commands/sandbox.rs`:

```rust
// Already exists:
const SANDBOX_FS_CHUNK_SIZE: usize = 16 * 1024 * 1024; // Line 33
const SANDBOX_UPLOAD_EXCLUDES: &[&str] = &["target"]; // Line 34

// Consider adding:
const DEFAULT_SANDBOX_FS_UPLOAD_CONCURRENCY: usize = 4; // Lower than volume due to connection overhead
```

### 6. Error Handling

Handle common error scenarios:

```rust
// Sandbox not running
if sandbox.status() != SandboxStatus::Running {
    bail!("Cannot upload files: sandbox {} is not running (status: {:?})", sandbox.id(), sandbox.status());
}

// Permission denied
if let Err(e) = fs.mkdir(&dir, true).await {
    if format!("{:?}", e).contains("EACCES") || format!("{:?}", e).contains("permission") {
        bail!("Permission denied creating directory '{}' in sandbox", dir);
    }
}

// Disk full
if let Err(e) = sandbox_file.write(&data).await {
    if format!("{:?}", e).contains("ENOSPC") || format!("{:?}", e).contains("space") {
        bail!("No space left on sandbox filesystem");
    }
}

// Connection timeout
if let Err(e) = SandboxFilesystem::new(&mut client, &sandbox).await {
    if format!("{:?}", e).contains("timeout") {
        bail!("Timeout connecting to sandbox filesystem. Is the sandbox running?");
    }
}
```

## Testing Strategy

### Unit Tests

Add tests in `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/commands/helpers.rs`:

```rust
#[cfg(test)]
mod tests {
    // ... existing tests ...

    #[test]
    fn build_full_path_handles_edge_cases() {
        assert_eq!(build_full_path("/workdir", "file.txt"), "/workdir/file.txt");
        assert_eq!(build_full_path("/workdir/", "file.txt"), "/workdir/file.txt");
        assert_eq!(build_full_path("/", "file.txt"), "/file.txt");
        assert_eq!(build_full_path("", "file.txt"), "/file.txt");
        assert_eq!(build_full_path("/workdir", "subdir/file.txt"), "/workdir/subdir/file.txt");
        assert_eq!(build_full_path("/workdir", "/abs/file.txt"), "/workdir/abs/file.txt");
    }

    #[test]
    fn collect_parent_dirs_extracts_all_ancestors() {
        let files = vec![
            VolumeUploadFile::new("a/b/c/file.txt".into(), vec![]),
            VolumeUploadFile::new("a/d/file.txt".into(), vec![]),
        ];
        let dirs = collect_parent_dirs(&files, "/workdir");
        assert!(dirs.contains("/workdir/a"));
        assert!(dirs.contains("/workdir/a/b"));
        assert!(dirs.contains("/workdir/a/b/c"));
        assert!(dirs.contains("/workdir/a/d"));
    }
}
```

### Integration Tests

Add tests in `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/cli_tests.rs`:

```rust
#[tokio::test]
async fn test_sandbox_create_upload_cwd_without_volume() {
    // Create a temp directory with test files
    let temp_dir = create_temp_dir("upload-cwd-no-vol");
    write_file(&temp_dir.join("file1.txt"), "content1");
    write_file(&temp_dir.join("subdir/file2.txt"), "content2");
    write_file(&temp_dir.join(".gitignore"), "ignored.txt\n");
    write_file(&temp_dir.join("ignored.txt"), "should be ignored");

    // Change to temp directory
    std::env::set_current_dir(&temp_dir).unwrap();

    // Run sandbox create with --upload-cwd but no --volume
    let output = run_cli(&["sandbox", "create", "--upload-cwd", "--timeout", "60"]).await;

    // Verify sandbox was created
    assert!(output.contains("sb-"));
    let sandbox_id = extract_sandbox_id(&output);

    // Verify files were uploaded
    let ls_output = run_cli(&["sandbox", "ls", &sandbox_id, "/workdir"]).await;
    assert!(ls_output.contains("file1.txt"));
    assert!(ls_output.contains("subdir"));
    assert!(!ls_output.contains("ignored.txt")); // Respects .gitignore

    // Cleanup
    run_cli(&["sandbox", "terminate", &sandbox_id]).await;
}

#[tokio::test]
async fn test_sandbox_create_upload_cwd_with_volume_unchanged() {
    // Verify existing behavior with volume is unchanged
    // ...
}

#[tokio::test]
async fn test_sandbox_create_upload_cwd_custom_workdir() {
    // Test --upload-cwd with --workdir /custom/path
    // ...
}

#[tokio::test]
async fn test_sandbox_create_upload_cwd_empty_dir() {
    // Test when current directory has no files (after gitignore)
    // Should print warning, not error
    // ...
}
```

### Manual Testing

Test matrix:

| Scenario | Command | Expected Outcome |
|----------|---------|------------------|
| Upload without volume | `modalrs sandbox create --upload-cwd` | Files copied to `/workdir` via sandbox FS |
| Upload with volume | `modalrs sandbox create --upload-cwd --volume myvol` | Files uploaded to volume (unchanged) |
| Upload to custom workdir | `modalrs sandbox create --upload-cwd --workdir /app` | Files copied to `/app` |
| Empty directory | `modalrs sandbox create --upload-cwd` (empty dir) | Warning printed, sandbox created |
| Gitignore respected | `modalrs sandbox create --upload-cwd` (with .gitignore) | Ignored files not uploaded |
| Target dir excluded | `modalrs sandbox create --upload-cwd` (with target/) | `target/` not uploaded |
| Large files | `modalrs sandbox create --upload-cwd` (with large files) | Files uploaded in chunks |
| Many files | `modalrs sandbox create --upload-cwd` (100+ files) | All files uploaded |

## Documentation Updates

### CLI Help Text

Update `modalrs sandbox create --help`:

```
--upload-cwd    Upload current directory to sandbox (respects .gitignore; skips 'target')
                If a volume is mounted at --workdir, uploads to the volume.
                Otherwise, uploads directly to the sandbox filesystem.
```

### AGENTS.md or README

Add examples:

```markdown
### Uploading Local Files to Sandboxes

**Without a volume (ephemeral sandbox):**
```bash
# Files are uploaded directly to the sandbox filesystem
modalrs sandbox create --upload-cwd
```

**With a volume (persistent storage):**
```bash
# Files are uploaded to the volume, which persists after sandbox termination
modalrs sandbox create --upload-cwd --volume myvolume
```

**Custom destination directory:**
```bash
modalrs sandbox create --upload-cwd --workdir /app
```

**Gitignore support:**
Files matching patterns in `.gitignore`, global gitignore, and `.git/info/exclude` are automatically excluded. The `target/` directory (Rust build artifacts) is always excluded.
```

## Dependencies

### Rust Crates (Already Available)

- `ignore` (0.4) - `.gitignore` parsing via `WalkBuilder`
- `futures-util` - Stream utilities for concurrent uploads
- `tokio` - Async runtime
- `anyhow` - Error handling
- `path_slash` - Windows path normalization

### Modal SDK Components (Already Available)

- `SandboxFilesystem` - Direct filesystem access to sandbox
- `SandboxFile` - File handle for read/write operations
- `VolumeUploadFile` - File payload struct (reused)
- `ModalClient` - gRPC client connection

## Potential Edge Cases

1. **Sandbox termination during upload**: Handle gracefully with clear error
2. **Sandbox not yet running**: Wait for sandbox to be running before upload
3. **Path conflicts**: Handle case where directory exists as file or vice versa
4. **Symlinks**: Decide whether to follow symlinks (current volume upload follows them)
5. **Empty files**: Ensure empty files are created correctly
6. **Binary files**: Ensure binary data is preserved
7. **Unicode filenames**: Test with non-ASCII characters in paths
8. **Very deep directories**: Test with deeply nested paths
9. **Read-only sandbox**: Detect and error early if sandbox filesystem is read-only

## Performance Considerations

1. **Sequential vs Parallel**:
   - Volume upload uses parallel uploads (default: `max(num_cpus, 32)`)
   - Sandbox FS upload may be limited by gRPC connection overhead
   - Consider lower default concurrency (4-8) for sandbox FS

2. **Connection Pool**:
   - Each `SandboxFilesystem` creates a new gRPC connection
   - For many files, connection overhead may dominate
   - Consider reusing connections or batching operations

3. **Chunked Writes**:
   - Use same chunk size as existing sandbox FS operations (16MB)
   - Prevents memory issues with large files

4. **Progress Reporting**:
   - Consider adding progress bar for large uploads
   - Show file count and total bytes uploaded

## Success Criteria

- [ ] `modalrs sandbox create --upload-cwd` works without `--volume`
- [ ] Files are uploaded to the sandbox filesystem at `--workdir` path
- [ ] `.gitignore` patterns are respected
- [ ] `target/` directory is excluded
- [ ] File permissions are preserved (where possible)
- [ ] Directories are created automatically
- [ ] Large files are handled correctly (chunked)
- [ ] Empty directories result in warning, not error
- [ ] Existing `--volume` behavior is unchanged
- [ ] Error messages are clear and actionable
- [ ] Unit tests pass
- [ ] Integration tests pass
- [ ] Documentation is updated

## Related Files

### Primary Files to Modify

| File | Changes |
|------|---------|
| `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/commands/sandbox.rs` | Modify `handle_sandbox_create()` to upload via sandbox FS when no volume |
| `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/commands/helpers.rs` | Add `upload_files_to_sandbox_filesystem_sequential()` function |

### Reference Files (Read Only)

| File | Purpose |
|------|---------|
| `/Users/mish/workspaces/experiments/modal-rs/crates/modal-rs/src/sandbox_filesystem.rs` | `SandboxFilesystem` API implementation |
| `/Users/mish/workspaces/experiments/modal-rs/crates/modal-rs/src/volume.rs` | Volume upload implementation (reference) |
| `/Users/mish/workspaces/experiments/modal-rs/crates/modal-rs/src/lib.rs` | SDK exports |
| `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/cli.rs` | CLI command definitions |

### Test Files

| File | Purpose |
|------|---------|
| `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/cli_tests.rs` | CLI integration tests |
| `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/commands/helpers.rs` | Helper unit tests |

## Implementation Checklist

- [ ] Add `upload_files_to_sandbox_filesystem_sequential()` in `helpers.rs`
- [ ] Add `build_full_path()` helper function in `helpers.rs`
- [ ] Add necessary imports to `sandbox.rs` and `helpers.rs`
- [ ] Modify `handle_sandbox_create()` to support upload without volume
- [ ] Restructure code to create sandbox before upload (when no volume)
- [ ] Add error handling for common failure scenarios
- [ ] Add unit tests for new helper functions
- [ ] Add integration tests for new upload behavior
- [ ] Verify existing volume upload behavior unchanged
- [ ] Update CLI help text
- [ ] Update documentation/examples
- [ ] Test with various file types and sizes
- [ ] Test gitignore patterns are respected
- [ ] Test edge cases (empty dirs, unicode names, etc.)
