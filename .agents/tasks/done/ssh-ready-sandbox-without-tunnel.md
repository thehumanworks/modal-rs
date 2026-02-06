# Feature Request: SSH-Ready Sandbox Creation Without Immediate Tunneling

## Overview

Enable users to create a Modal sandbox that is **SSH-ready** (with SSH public keys copied and port 22 enabled) without requiring the `--ssh` flag and without blocking on SSH tunnel establishment during sandbox creation. This allows users to create sandboxes quickly and establish SSH connections later on-demand.

## Current Behavior

Currently, when a user runs:
```bash
modalrs sandbox create --ssh -k ~/.ssh/id_ed25519.pub
```

The following happens **synchronously during sandbox creation**:
1. Sandbox is created with port 22 exposed as an unencrypted port
2. SSH public keys are loaded from file paths or URLs
3. Keys are written to `/root/.ssh/authorized_keys` inside the sandbox
4. The `sshd` daemon is started with proper configuration
5. The CLI **waits** for the SSH tunnel to be exposed by Modal's infrastructure
6. Finally, SSH connection info (host and port) is printed to the user

This is implemented in `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/commands/sandbox.rs:589-616`:
```rust
if ssh {
    let options = apply_ssh_sources(
        SandboxSshOptions::default(),
        &pub_key_sources,
        &local_secrets,
    ).await?;
    let info = client
        .sandboxes()
        .start_ssh_tunnel(&sandbox, options)
        .await?;
    eprintln!("Host: {}", info.host);
    eprintln!("Port: {}", info.port);
}
```

The `start_ssh_tunnel()` function performs all three steps (write keys, start sshd, wait for tunnel).

## Desired Behavior

Users should be able to run:
```bash
modalrs sandbox create --ssh-ready -k ~/.ssh/id_ed25519.pub
```

This should:
1. ✅ Create the sandbox with port 22 exposed as an unencrypted port
2. ✅ Load and validate SSH public keys from file paths or URLs
3. ✅ Write the keys to `/root/.ssh/authorized_keys` inside the sandbox
4. ✅ Start the `sshd` daemon with proper configuration
5. ❌ **NOT** wait for the SSH tunnel to be exposed
6. ✅ Return immediately after sshd is started
7. ✅ Print the sandbox ID for later use

Then, users can later run:
```bash
modalrs sandbox ssh <sandbox-id>
```

This should:
1. ✅ Connect to an existing sandbox by ID
2. ✅ Wait for the SSH tunnel to be exposed (if not already)
3. ✅ Print SSH connection info (host, port, and SSH command)
4. ✅ Optionally, directly establish an SSH connection

## Implementation Details

### 1. Code Locations

#### Rust Codebase
- **CLI command definitions**: `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/commands/sandbox.rs`
  - `CreateArgs` struct (lines ~150-200): Add new `--ssh-ready` flag
  - `handle_create()` function (lines ~450-620): Handle the new flag

- **Core SSH logic**: `/Users/mish/workspaces/experiments/modal-rs/crates/modal-rs/src/sandbox.rs`
  - `SandboxOptions::with_ssh_port()` (lines 164-176): Ensures port 22 is exposed
  - `start_ssh_tunnel_inner()` (lines 1615-1624): Orchestrates all three SSH setup steps
  - `sandbox_write_authorized_keys_inner()` (lines 1543-1583): Writes SSH keys
  - `sandbox_start_sshd_inner()` (lines 1521-1541): Starts sshd daemon
  - `sandbox_wait_for_ssh_tunnel_inner()` (lines 1585-1613): Waits for tunnel exposure
  - `build_sshd_start_script()` (lines 2278-2317): Generates the sshd startup script

#### Python Implementation (Reference)
- **Similar functionality exists**: `/Users/mish/workspaces/experiments/modal-rs/modalpy/src/modalpy/sandbox.py`
  - `setup_and_start_ssh_tunnel()` (lines 200-278): Separate function for post-creation SSH setup
  - `create()` (lines 296-341): Always creates sandboxes with `unencrypted_ports=[22]`
  - The Python implementation already has this pattern: sandboxes are created SSH-ready, and SSH tunnel setup happens separately

### 2. Refactoring Required

#### Step 1: Split SSH Setup into Phases

Create new functions in `/Users/mish/workspaces/experiments/modal-rs/crates/modal-rs/src/sandbox.rs`:

```rust
/// Phase 1: Prepare sandbox for SSH (write keys + start sshd, no waiting)
pub async fn prepare_ssh_tunnel(
    &self,
    sandbox: &Sandbox,
    options: SandboxSshOptions,
) -> Result<()> {
    sandbox_write_authorized_keys_inner(self, sandbox, &options.pub_keys).await?;
    sandbox_start_sshd_inner(self, sandbox, &options).await?;
    Ok(())
}

/// Phase 2: Wait for SSH tunnel and get connection info
pub async fn get_ssh_tunnel_info(
    &self,
    sandbox: &Sandbox,
    options: SandboxSshOptions,
) -> Result<SshTunnelInfo> {
    sandbox_wait_for_ssh_tunnel_inner(self, sandbox, &options).await
}
```

Keep the existing `start_ssh_tunnel()` for backward compatibility:
```rust
/// Complete SSH tunnel setup (all phases)
pub async fn start_ssh_tunnel(
    &self,
    sandbox: &Sandbox,
    options: SandboxSshOptions,
) -> Result<SshTunnelInfo> {
    self.prepare_ssh_tunnel(sandbox, options.clone()).await?;
    self.get_ssh_tunnel_info(sandbox, options).await
}
```

#### Step 2: Add CLI Flags

In `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/commands/sandbox.rs`, modify `CreateArgs`:

```rust
#[derive(Args, Debug)]
pub struct CreateArgs {
    // Existing flags...

    #[arg(long, help = "Start sshd and print SSH connection info")]
    ssh: bool,

    #[arg(
        long = "ssh-ready",
        help = "Prepare sandbox for SSH (copy keys, enable port 22, start sshd) without waiting for tunnel",
        conflicts_with = "ssh"
    )]
    ssh_ready: bool,

    #[arg(
        long = "pub-key-source",
        alias = "pubkey-source",
        short = 'k',
        help = "SSH public key sources (file path or URL)",
        required_if_eq("ssh_ready", "true")
    )]
    pub_key_source: Vec<String>,

    // ... rest of args
}
```

**Key points:**
- `--ssh` and `--ssh-ready` are mutually exclusive (use `conflicts_with`)
- Both flags require `--pub-key-source` / `-k`
- Both flags cause port 22 to be exposed

#### Step 3: Update `handle_create()`

In `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/commands/sandbox.rs`:

```rust
pub async fn handle_create(args: CreateArgs, client: &Client) -> Result<()> {
    // ... existing setup code ...

    // Enable SSH port if either flag is set
    let enable_ssh_port = args.ssh || args.ssh_ready;

    // Create sandbox with appropriate options
    let sandbox = client
        .sandboxes()
        .create(sandbox_name, image, sandbox_options)
        .await?;

    eprintln!("Sandbox created: {}", sandbox.object_id);

    // Handle SSH setup based on flag
    if args.ssh {
        // Full SSH setup (existing behavior)
        let options = apply_ssh_sources(
            SandboxSshOptions::default(),
            &args.pub_key_source,
            &local_secrets,
        ).await?;
        let info = client
            .sandboxes()
            .start_ssh_tunnel(&sandbox, options)
            .await?;
        eprintln!("Host: {}", info.host);
        eprintln!("Port: {}", info.port);
        eprintln!("\nSSH command: ssh root@{} -p {}", info.host, info.port);
    } else if args.ssh_ready {
        // SSH-ready mode (new behavior)
        let options = apply_ssh_sources(
            SandboxSshOptions::default(),
            &args.pub_key_source,
            &local_secrets,
        ).await?;
        client
            .sandboxes()
            .prepare_ssh_tunnel(&sandbox, options)
            .await?;
        eprintln!("SSH setup complete. Port 22 is enabled and sshd is running.");
        eprintln!("\nTo connect later, run:");
        eprintln!("  modalrs sandbox ssh {}", sandbox.object_id);
    }

    Ok(())
}
```

#### Step 4: Add `sandbox ssh` Subcommand

Create a new subcommand in `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/commands/sandbox.rs`:

```rust
#[derive(Args, Debug)]
pub struct SshArgs {
    #[arg(help = "Sandbox ID to connect to")]
    sandbox_id: String,

    #[arg(
        long,
        help = "Connect directly via SSH (requires 'ssh' command in PATH)"
    )]
    connect: bool,

    #[arg(
        long = "secret-key",
        help = "Environment variable keys to forward via SSH SendEnv"
    )]
    secret_keys: Vec<String>,
}

pub async fn handle_ssh(args: SshArgs, client: &Client) -> Result<()> {
    let sandbox = client.sandboxes().get(&args.sandbox_id).await?;

    // Build SSH options with secret keys
    let mut options = SandboxSshOptions::default();
    for key in &args.secret_keys {
        options = options.with_secret_key(key.clone());
    }

    // Wait for tunnel and get connection info
    let info = client
        .sandboxes()
        .get_ssh_tunnel_info(&sandbox, options.clone())
        .await?;

    eprintln!("SSH tunnel ready:");
    eprintln!("  Host: {}", info.host);
    eprintln!("  Port: {}", info.port);
    eprintln!("  User: root");

    // Build SSH command
    let mut ssh_cmd = vec!["ssh".to_string(), "-o".to_string(), "StrictHostKeyChecking=accept-new".to_string()];
    for key in &args.secret_keys {
        ssh_cmd.push("-o".to_string());
        ssh_cmd.push(format!("SendEnv={}", key));
    }
    ssh_cmd.push(format!("root@{}", info.host));
    ssh_cmd.push("-p".to_string());
    ssh_cmd.push(info.port.to_string());

    eprintln!("\nSSH command:");
    eprintln!("  {}", ssh_cmd.join(" "));

    // Optionally connect directly
    if args.connect {
        use std::process::Command;
        let status = Command::new("ssh")
            .args(&ssh_cmd[1..]) // Skip "ssh" itself
            .status()?;

        if !status.success() {
            return Err(anyhow::anyhow!("SSH connection failed"));
        }
    }

    Ok(())
}
```

Add to the `SandboxCommand` enum:
```rust
#[derive(Subcommand, Debug)]
pub enum SandboxCommand {
    Create(CreateArgs),
    Ssh(SshArgs),  // New subcommand
    // ... other subcommands
}
```

Update the main handler:
```rust
match args.command {
    SandboxCommand::Create(create_args) => handle_create(create_args, &client).await,
    SandboxCommand::Ssh(ssh_args) => handle_ssh(ssh_args, &client).await,
    // ... other handlers
}
```

### 3. Configuration Constants

These are already defined in `/Users/mish/workspaces/experiments/modal-rs/crates/modal-rs/src/sandbox.rs:39-47`:

```rust
const DEFAULT_SSH_START_TIMEOUT_SECS: u32 = 30;
const DEFAULT_SSH_TUNNEL_TIMEOUT_SECS: f32 = 2.0;
const DEFAULT_SSH_TUNNEL_RETRIES: u32 = 5;
const DEFAULT_SSH_RETRY_BACKOFF_SECONDS: f32 = 0.5;
const DEFAULT_SSH_MAX_BACKOFF_SECONDS: f32 = 4.0;
const SSH_PORT: u32 = 22;
```

These should remain the same, but consider adding:
```rust
const SSH_READY_NO_WAIT: bool = true; // Flag to skip tunnel waiting in ssh-ready mode
```

### 4. Public Key Validation

The existing implementation already handles:
- File path expansion (including `~`) - `/Users/mish/workspaces/experiments/modal-rs/crates/modal-rs/src/sandbox.rs:427`
- HTTP/HTTPS URL fetching - `/Users/mish/workspaces/experiments/modal-rs/crates/modal-rs/src/sandbox.rs:474`
- Private key detection and rejection - `/Users/mish/workspaces/experiments/modal-rs/crates/modal-rs/src/sandbox.rs:346-393`
- Multi-key parsing (one per line)
- Deduplication
- UTF-8 validation

This logic should be reused as-is.

### 5. SSHD Configuration

The existing `build_sshd_start_script()` (lines 2278-2317) generates a comprehensive startup script that:
- Creates necessary directories
- Generates SSH host keys
- Kills any existing sshd process
- Configures environment variable forwarding for secrets
- Sets proper file permissions
- Starts sshd with secure defaults

This script should continue to be used without modification.

### 6. Error Handling

Ensure proper error messages for common failure scenarios:

```rust
// If sandbox wasn't created with port 22 enabled
if tunnels.get(&22).is_none() {
    return Err(anyhow::anyhow!(
        "Port 22 is not exposed on this sandbox. Create it with --ssh-ready or --ssh flag."
    ));
}

// If sshd is not running
// (This is harder to detect; the wait_for_tunnel will timeout)
// Consider adding a health check: sb.exec("pgrep", "sshd").wait()

// If public keys weren't loaded
if pub_keys.is_empty() {
    return Err(anyhow::anyhow!(
        "No SSH public keys provided. Use -k or --pub-key-source."
    ));
}
```

## Testing Strategy

### Unit Tests

Add tests in `/Users/mish/workspaces/experiments/modal-rs/crates/modal-rs/src/sandbox.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_prepare_ssh_tunnel_without_waiting() {
        // Mock client and sandbox
        // Verify that prepare_ssh_tunnel completes quickly
        // Verify that sshd is started
        // Verify that it doesn't wait for tunnel exposure
    }

    #[tokio::test]
    async fn test_get_ssh_tunnel_info_waits() {
        // Mock client and sandbox
        // Verify that get_ssh_tunnel_info waits for tunnel
        // Verify that it returns connection info
    }
}
```

### Integration Tests

1. **Create SSH-ready sandbox**:
   ```bash
   modalrs sandbox create --ssh-ready -k ~/.ssh/id_ed25519.pub
   # Should complete in < 10 seconds
   # Should print sandbox ID
   ```

2. **Connect to SSH-ready sandbox**:
   ```bash
   modalrs sandbox ssh <sandbox-id>
   # Should wait for tunnel (if not ready)
   # Should print connection info
   ```

3. **Direct SSH connection**:
   ```bash
   modalrs sandbox ssh <sandbox-id> --connect
   # Should establish SSH connection
   ```

4. **Backward compatibility**:
   ```bash
   modalrs sandbox create --ssh -k ~/.ssh/id_ed25519.pub
   # Should behave as before (wait for tunnel during creation)
   ```

### Manual Testing

Test matrix:

| Scenario | Command | Expected Outcome |
|----------|---------|------------------|
| SSH-ready with file key | `modalrs sandbox create --ssh-ready -k ~/.ssh/id_ed25519.pub` | Quick creation, port 22 enabled, sshd running |
| SSH-ready with URL key | `modalrs sandbox create --ssh-ready -k https://github.com/username.keys` | Quick creation, keys fetched and loaded |
| SSH-ready then connect | `modalrs sandbox create --ssh-ready ...` then `modalrs sandbox ssh <id>` | Second command waits and prints connection info |
| Legacy --ssh flag | `modalrs sandbox create --ssh -k ~/.ssh/id_ed25519.pub` | Existing behavior (waits during creation) |
| Conflict flags | `modalrs sandbox create --ssh --ssh-ready ...` | Error: flags are mutually exclusive |
| Missing keys | `modalrs sandbox create --ssh-ready` | Error: -k required |
| Connect with --connect | `modalrs sandbox ssh <id> --connect` | Direct SSH connection established |

## Documentation Updates

### 1. CLI Help Text

Ensure `modalrs sandbox create --help` shows:
```
--ssh                  Start sshd and wait for SSH tunnel (prints connection info immediately)
--ssh-ready            Prepare for SSH without waiting (faster creation, connect later)
-k, --pub-key-source   SSH public key sources (file path or URL)
```

Ensure `modalrs sandbox ssh --help` shows:
```
Connect to a sandbox via SSH

Usage: modalrs sandbox ssh [OPTIONS] <SANDBOX_ID>

Arguments:
  <SANDBOX_ID>  Sandbox ID to connect to

Options:
      --connect              Connect directly via SSH
      --secret-key <KEY>     Environment variable keys to forward via SSH
```

### 2. README / User Guide

Add examples:

```markdown
### Creating SSH-ready sandboxes

**Option 1: SSH-ready mode (faster, connect later)**
```bash
# Create sandbox with SSH prepared but don't wait
modalrs sandbox create --ssh-ready -k ~/.ssh/id_ed25519.pub

# Later, connect to it
modalrs sandbox ssh sb-xyz123 --connect
```

**Option 2: Full SSH mode (wait during creation)**
```bash
# Create and immediately get connection info
modalrs sandbox create --ssh -k ~/.ssh/id_ed25519.pub
# Prints: Host: xxx.modal.host
#         Port: 12345
```

### Loading SSH keys from multiple sources
```bash
modalrs sandbox create --ssh-ready \
  -k ~/.ssh/id_ed25519.pub \
  -k ~/.ssh/id_rsa.pub \
  -k https://github.com/username.keys
```

### Forwarding environment variables
```bash
modalrs sandbox ssh sb-xyz123 --secret-key ANTHROPIC_API_KEY --connect
```
```

## Python Implementation Reference

The Python implementation in `/Users/mish/workspaces/experiments/modal-rs/modalpy/src/modalpy/sandbox.py` already follows this pattern:

1. **Sandbox creation** (lines 296-341): Always creates with `unencrypted_ports=[22]`
2. **SSH setup** (lines 200-278): Separate function `setup_and_start_ssh_tunnel()` that:
   - Loads public keys from paths or URLs
   - Writes keys to `/root/.ssh/authorized_keys`
   - Starts sshd
   - Waits for and returns tunnel info

The Rust implementation should mirror this separation of concerns.

## Benefits

1. **Faster sandbox creation**: Users don't have to wait for tunnel exposure (~2-10 seconds saved)
2. **Flexibility**: Users can create sandboxes in bulk and connect later
3. **Better UX**: Clear separation between "prepare" and "connect" phases
4. **Backward compatibility**: Existing `--ssh` flag behavior unchanged
5. **Consistency**: Matches the Python implementation pattern

## Potential Edge Cases

1. **Sandbox terminated before connection**: Handle gracefully with clear error
2. **Port 22 not exposed**: Detect and provide helpful error message
3. **SSHD not running**: Detect (via `pgrep sshd`) and restart if needed
4. **Tunnel not exposed**: Wait with exponential backoff (existing logic)
5. **Multiple SSH connections**: Ensure multiple `modalrs sandbox ssh` calls work

## Success Criteria

- [ ] `modalrs sandbox create --ssh-ready` completes in < 10 seconds
- [ ] Port 22 is exposed and accessible
- [ ] SSH keys are written correctly
- [ ] SSHD is running and configured properly
- [ ] `modalrs sandbox ssh <id>` establishes connection
- [ ] `modalrs sandbox ssh <id> --connect` works
- [ ] Existing `--ssh` flag behavior unchanged
- [ ] Flags `--ssh` and `--ssh-ready` conflict properly
- [ ] Error messages are clear and actionable
- [ ] Documentation is complete and accurate

## Related Files

### Rust Codebase
- `/Users/mish/workspaces/experiments/modal-rs/modalrs/src/commands/sandbox.rs` - CLI commands
- `/Users/mish/workspaces/experiments/modal-rs/crates/modal-rs/src/sandbox.rs` - Core SSH logic
- `/Users/mish/workspaces/experiments/modal-rs/crates/modal-rs/examples/ssh_tunnel.rs` - Example usage

### Python Reference Implementation
- `/Users/mish/workspaces/experiments/modal-rs/modalpy/src/modalpy/sandbox.py` - Python implementation
- `/Users/mish/workspaces/experiments/modal-rs/modalpy/tests/test_sandbox_ssh.py` - SSH helper tests

### Configuration
- Git status shows modifications to `modalpy/src/modalpy/sandbox.py`
- Git branch: `main`
- Recent commits include sandbox and modalpy updates

## Implementation Checklist

- [ ] Add `prepare_ssh_tunnel()` and `get_ssh_tunnel_info()` functions in `crates/modal-rs/src/sandbox.rs`
- [ ] Add `--ssh-ready` flag to `CreateArgs` in `modalrs/src/commands/sandbox.rs`
- [ ] Update `handle_create()` to support `--ssh-ready` mode
- [ ] Add `SshArgs` struct and `handle_ssh()` function for new `sandbox ssh` subcommand
- [ ] Add `Ssh` variant to `SandboxCommand` enum
- [ ] Update main command dispatcher to route `sandbox ssh` calls
- [ ] Add unit tests for new functions
- [ ] Add integration tests for new workflows
- [ ] Update CLI help text
- [ ] Update documentation with examples
- [ ] Test backward compatibility with `--ssh` flag
- [ ] Test conflict between `--ssh` and `--ssh-ready`
- [ ] Test edge cases (terminated sandbox, missing port, etc.)
- [ ] Verify error messages are clear and actionable
