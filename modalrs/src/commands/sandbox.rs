use std::collections::HashMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use clap::{ArgGroup, Args, Subcommand};
use futures_util::stream::{self, StreamExt};
use ignore::WalkBuilder;
use modal_rs::agent_images::{
    AgentImageKind, DEFAULT_IMAGE_BUILDER_APP, ensure_image_builder_app, resolve_agent_image,
};
use modal_rs::{
    AppOptions, Image, ModalClient, Sandbox, SandboxExecExitStatus, SandboxExecOptions,
    SandboxFilesystem, SandboxListOptions, SandboxLogFileDescriptor, SandboxLogsOptions,
    SandboxOptions, SandboxSshOptions, SandboxVolumeMount, SecretFromNameOptions, SystemErrorCode,
    VolumeFromNameOptions, VolumeFsVersion, VolumeUploadFile, VolumeUploadOptions,
};
use path_slash::PathExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::{Duration, sleep};

use crate::commands::{
    env_name,
    helpers::{UploadCollectOptions, collect_upload_files_with_options},
    output::OutputStyle,
};

pub(crate) fn default_put_concurrency() -> usize {
    std::cmp::max(num_cpus::get(), 32)
}

const SANDBOX_FS_CHUNK_SIZE: usize = 16 * 1024 * 1024;
const SANDBOX_UPLOAD_EXCLUDES: &[&str] = &["target"];

#[derive(Args)]
pub struct SandboxArgs {
    #[command(subcommand)]
    pub command: SandboxCommands,
}

#[derive(Subcommand)]
pub enum SandboxCommands {
    /// Create a sandbox
    #[command(group = ArgGroup::new("ssh_mode").args(["ssh", "ssh_ready"]))]
    Create {
        #[arg(help = "Sandbox name")]
        name: Option<String>,
        #[arg(
            long,
            help = "Volume to mount (name or name:/abs/path). If multiple volumes are specified, mount paths are required."
        )]
        volume: Vec<String>,
        #[arg(long = "modal-secret", help = "Attach named Modal secret")]
        modal_secret: Vec<String>,
        #[arg(
            long = "local-secret",
            help = "Read KEY from local env and attach as an ephemeral secret"
        )]
        local_secret: Vec<String>,
        #[arg(
            long,
            help = "Start sshd and wait for SSH tunnel info (prints connection info)",
            conflicts_with = "ssh_ready"
        )]
        ssh: bool,
        #[arg(
            long = "ssh-ready",
            help = "Prepare SSH access (copy keys, start sshd) without waiting for tunnel",
            conflicts_with = "ssh"
        )]
        ssh_ready: bool,
        #[arg(
            long = "pub-key-source",
            alias = "pubkey-source",
            short = 'k',
            help = "SSH public key sources (file path or URL)",
            requires = "ssh_mode",
            required_if_eq_any = [("ssh", "true"), ("ssh_ready", "true")]
        )]
        pub_key_source: Vec<String>,
        #[arg(long, help = "App name", default_value = "modalrs")]
        app: String,
        #[arg(
            long,
            help = "Image ID or agent alias (base, codex, claude_code, gemini, opencode)"
        )]
        image: Option<String>,
        #[arg(
            long,
            default_value = "/workdir",
            help = "Working directory / mount path (absolute path)"
        )]
        workdir: String,
        #[arg(long, help = "Encrypted port to open")]
        port: Vec<u16>,
        #[arg(long = "port-plain", help = "Unencrypted port to open")]
        port_plain: Vec<u16>,
        #[arg(long, help = "Timeout in seconds", default_value = "300")]
        timeout: u32,
        #[arg(long, help = "Idle timeout in seconds")]
        idle_timeout: Option<u32>,
        #[arg(
            long,
            help = "Upload current directory (respects .gitignore; skips target). If a volume is mounted at --workdir, upload to the volume; otherwise upload to the sandbox filesystem."
        )]
        upload_cwd: bool,
        #[arg(
            long,
            default_value_t = default_put_concurrency(),
            help = "Parallel upload concurrency"
        )]
        put_concurrency: usize,
        #[arg(
            long,
            short = 'c',
            help = "Command to run after sandbox creation (executed via sh -c)"
        )]
        cmd: Option<String>,
    },
    /// Get a sandbox ID from its name
    Id {
        #[arg(help = "Sandbox name")]
        sandbox_name: String,
        #[arg(long, help = "App name")]
        app: String,
    },
    /// List sandboxes
    List {
        #[arg(long, help = "App name to filter by")]
        app: Option<String>,
        #[arg(long, help = "Output as JSON")]
        json: bool,
    },
    /// Terminate a sandbox
    Terminate {
        #[arg(help = "Sandbox ID")]
        sandbox_id: Option<String>,
        #[arg(
            long,
            help = "App name (required with --name)",
            requires = "sandbox_name"
        )]
        app: Option<String>,
        #[arg(
            long = "name",
            help = "Sandbox name (requires --app)",
            requires = "app",
            conflicts_with = "sandbox_id"
        )]
        sandbox_name: Option<String>,
    },
    /// Execute a command in a sandbox
    Exec {
        #[arg(help = "Sandbox ID")]
        sandbox_id: String,
        #[arg(trailing_var_arg = true, required = true, help = "Command to execute")]
        command: Vec<String>,
        #[arg(long, help = "Allocate a PTY")]
        pty: bool,
    },
    /// Stream logs from a sandbox
    Logs {
        #[arg(help = "Sandbox ID")]
        sandbox_id: String,
        #[arg(long, help = "Show timestamps")]
        timestamps: bool,
        #[arg(short, long, help = "Follow log output")]
        follow: bool,
    },
    /// Wait for a sandbox to complete
    Wait {
        #[arg(help = "Sandbox ID")]
        sandbox_id: String,
        #[arg(long, help = "Timeout in seconds")]
        timeout: Option<u32>,
    },
    /// Wait for SSH tunnel info and optionally connect.
    Ssh {
        #[arg(help = "Sandbox ID")]
        sandbox_id: String,
        #[arg(
            long = "pub-key-source",
            alias = "pubkey-source",
            short = 'k',
            help = "SSH public key sources (file path or URL)"
        )]
        pub_key_source: Vec<String>,
        #[arg(long = "secret-key", help = "Env keys to export in SSH sessions")]
        secret_key: Vec<String>,
        #[arg(long, help = "Connect directly using ssh after tunnel is ready")]
        connect: bool,
        #[arg(long, default_value = "30", help = "sshd start timeout in seconds")]
        timeout: u32,
        #[arg(long, default_value = "2", help = "Tunnel poll timeout in seconds")]
        tunnel_timeout: f32,
        #[arg(long, default_value = "5", help = "Tunnel retries on timeout")]
        retries: u32,
    },
    /// List tunnels for a sandbox
    Tunnels {
        #[arg(help = "Sandbox ID")]
        sandbox_id: String,
        #[arg(long, help = "Output as JSON")]
        json: bool,
    },
    /// List files in a sandbox filesystem
    Ls {
        #[arg(help = "Sandbox ID")]
        sandbox_id: String,
        #[arg(help = "Path to list")]
        path: String,
    },
    /// Create a directory in a sandbox filesystem
    Mkdir {
        #[arg(help = "Sandbox ID")]
        sandbox_id: String,
        #[arg(help = "Path to create")]
        path: String,
        #[arg(short, long, help = "Create parent directories")]
        parents: bool,
    },
    /// Remove a file or directory in a sandbox filesystem
    Rm {
        #[arg(help = "Sandbox ID")]
        sandbox_id: String,
        #[arg(help = "Path to remove")]
        path: String,
        #[arg(short, long, help = "Recursive delete")]
        recursive: bool,
    },
    /// Upload a file or directory to a sandbox filesystem
    Put {
        #[arg(help = "Sandbox ID")]
        sandbox_id: String,
        #[arg(help = "Local path")]
        local_path: String,
        #[arg(help = "Remote path")]
        remote_path: Option<String>,
        #[arg(short, long, help = "Overwrite existing files")]
        force: bool,
        #[arg(
            long,
            default_value_t = default_put_concurrency(),
            help = "Parallel upload concurrency"
        )]
        concurrency: usize,
    },
    /// Download a file or directory from a sandbox filesystem
    Get {
        #[arg(help = "Sandbox ID")]
        sandbox_id: String,
        #[arg(help = "Remote path")]
        remote_path: String,
        #[arg(help = "Local destination (- for stdout)")]
        local_destination: Option<String>,
        #[arg(short, long, help = "Download recursively")]
        recursive: bool,
        #[arg(short, long, help = "Overwrite existing files")]
        force: bool,
    },
    /// Copy between local and sandbox filesystem paths
    Cp {
        #[arg(help = "Source path (local or SANDBOX_ID:/abs/path)")]
        src: String,
        #[arg(help = "Destination path (local or SANDBOX_ID:/abs/path)")]
        dst: String,
        #[arg(short, long, help = "Recursive copy")]
        recursive: bool,
        #[arg(short, long, help = "Overwrite existing files")]
        force: bool,
        #[arg(
            long,
            default_value_t = default_put_concurrency(),
            help = "Parallel upload concurrency"
        )]
        concurrency: usize,
    },
}

pub async fn run(args: SandboxArgs, env: Option<String>) -> Result<()> {
    match args.command {
        SandboxCommands::Create {
            name,
            volume,
            modal_secret,
            local_secret,
            ssh,
            ssh_ready,
            pub_key_source,
            app,
            image,
            workdir,
            port,
            port_plain,
            timeout,
            idle_timeout,
            upload_cwd,
            put_concurrency,
            cmd,
        } => {
            create(CreateParams {
                env,
                name,
                volumes: volume,
                modal_secrets: modal_secret,
                local_secrets: local_secret,
                ssh,
                ssh_ready,
                pub_key_sources: pub_key_source,
                app_name: app,
                image_id: image,
                workdir,
                encrypted_ports: port,
                unencrypted_ports: port_plain,
                timeout,
                idle_timeout,
                upload_cwd,
                put_concurrency,
                cmd,
            })
            .await
        }
        SandboxCommands::Id { sandbox_name, app } => id(env, sandbox_name, app).await,
        SandboxCommands::List { app, json } => list(env, app, json).await,
        SandboxCommands::Terminate {
            sandbox_id,
            app,
            sandbox_name,
        } => terminate(env, app, sandbox_id, sandbox_name).await,
        SandboxCommands::Exec {
            sandbox_id,
            command,
            pty,
        } => exec(&sandbox_id, command, pty).await,
        SandboxCommands::Logs {
            sandbox_id,
            timestamps,
            follow,
        } => logs(env, &sandbox_id, timestamps, follow).await,
        SandboxCommands::Wait {
            sandbox_id,
            timeout,
        } => wait(env, &sandbox_id, timeout).await,
        SandboxCommands::Ssh {
            sandbox_id,
            pub_key_source,
            secret_key,
            connect,
            timeout,
            tunnel_timeout,
            retries,
        } => {
            ssh(
                &sandbox_id,
                &pub_key_source,
                secret_key,
                connect,
                timeout,
                tunnel_timeout,
                retries,
            )
            .await
        }
        SandboxCommands::Tunnels { sandbox_id, json } => tunnels(&sandbox_id, json).await,
        SandboxCommands::Ls { sandbox_id, path } => ls(&sandbox_id, &path).await,
        SandboxCommands::Mkdir {
            sandbox_id,
            path,
            parents,
        } => mkdir(&sandbox_id, &path, parents).await,
        SandboxCommands::Rm {
            sandbox_id,
            path,
            recursive,
        } => rm(&sandbox_id, &path, recursive).await,
        SandboxCommands::Put {
            sandbox_id,
            local_path,
            remote_path,
            force,
            concurrency,
        } => {
            put(
                &sandbox_id,
                &local_path,
                remote_path.as_deref(),
                force,
                concurrency,
            )
            .await
        }
        SandboxCommands::Get {
            sandbox_id,
            remote_path,
            local_destination,
            recursive,
            force,
        } => {
            get(
                &sandbox_id,
                &remote_path,
                local_destination.as_deref(),
                recursive,
                force,
            )
            .await
        }
        SandboxCommands::Cp {
            src,
            dst,
            recursive,
            force,
            concurrency,
        } => cp(&src, &dst, recursive, force, concurrency).await,
    }
}

const DEFAULT_IMAGE_ID: &str = "im-WvQtea3MvL6X7KP65Rtv3n";

struct CreateParams {
    env: Option<String>,
    name: Option<String>,
    volumes: Vec<String>,
    modal_secrets: Vec<String>,
    local_secrets: Vec<String>,
    ssh: bool,
    ssh_ready: bool,
    pub_key_sources: Vec<String>,
    app_name: String,
    image_id: Option<String>,
    workdir: String,
    encrypted_ports: Vec<u16>,
    unencrypted_ports: Vec<u16>,
    timeout: u32,
    idle_timeout: Option<u32>,
    upload_cwd: bool,
    put_concurrency: usize,
    cmd: Option<String>,
}

#[derive(Debug, Clone)]
struct GitRepoInfo {
    user_name: Option<String>,
    user_email: Option<String>,
    default_branch: Option<String>,
}

/// Execute a command in the sandbox and stream output to stderr.
async fn run_sandbox_cmd_streaming(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    workdir: &str,
    cmd: &str,
) -> Result<i32> {
    let command = vec!["sh".to_string(), "-c".to_string(), cmd.to_string()];
    let options = SandboxExecOptions::new(command).with_workdir(workdir.to_string());
    let mut exec = client.sandboxes().exec_stream(sandbox, options).await?;

    let mut stdout_rx = exec.take_stdout().context("no stdout")?;
    let mut stderr_rx = exec.take_stderr().context("no stderr")?;
    let wait_handle = exec.take_wait().context("no wait handle")?;

    let stdout_task = tokio::spawn(async move {
        let mut out = tokio::io::stderr();
        while let Some(chunk) = stdout_rx.recv().await {
            if let Ok(data) = chunk {
                if !data.is_empty() {
                    let _ = out.write_all(&data).await;
                    let _ = out.flush().await;
                }
            }
        }
    });

    let stderr_task = tokio::spawn(async move {
        let mut out = tokio::io::stderr();
        while let Some(chunk) = stderr_rx.recv().await {
            if let Ok(data) = chunk {
                if !data.is_empty() {
                    let _ = out.write_all(&data).await;
                    let _ = out.flush().await;
                }
            }
        }
    });

    let exit_status = wait_handle
        .await
        .context("wait failed")?
        .context("exec failed")?;

    let _ = tokio::time::timeout(
        Duration::from_millis(500),
        futures_util::future::join(stdout_task, stderr_task),
    )
    .await;

    match exit_status {
        SandboxExecExitStatus::Code(code) => Ok(code),
        SandboxExecExitStatus::Signal(sig) => bail!("command killed by signal {}", sig),
    }
}

async fn create(params: CreateParams) -> Result<()> {
    let CreateParams {
        env,
        name,
        volumes,
        modal_secrets,
        local_secrets,
        ssh,
        ssh_ready,
        pub_key_sources,
        app_name,
        image_id,
        workdir,
        encrypted_ports,
        unencrypted_ports,
        timeout,
        idle_timeout,
        upload_cwd,
        put_concurrency,
        cmd,
    } = params;

    let has_github_token = has_github_token_secret(&modal_secrets, &local_secrets);
    let cwd = if upload_cwd || has_github_token {
        Some(std::env::current_dir().context("resolve current working directory")?)
    } else {
        None
    };
    let git_info = cwd.as_ref().and_then(|cwd| git_repo_info(cwd));

    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let workdir = normalize_abs_path(&workdir)?;

    let app = client
        .app()
        .from_name(&app_name, &environment, AppOptions::create_if_missing())
        .await?;

    let image = resolve_sandbox_image(
        &mut client,
        &environment,
        image_id.as_deref().unwrap_or(DEFAULT_IMAGE_ID),
    )
    .await?;

    let mut sandbox_options = SandboxOptions::default()
        .with_workdir(&workdir)
        .with_timeout(timeout);

    if let Some(name) = name {
        sandbox_options = sandbox_options.with_name(name);
    }

    if !encrypted_ports.is_empty() {
        let ports = encrypted_ports.into_iter().map(u32::from).collect();
        sandbox_options = sandbox_options.with_encrypted_ports(ports);
    }

    if !unencrypted_ports.is_empty() {
        let ports = unencrypted_ports.into_iter().map(u32::from).collect();
        sandbox_options = sandbox_options.with_unencrypted_ports(ports);
    }

    if let Some(idle_timeout) = idle_timeout {
        sandbox_options = sandbox_options.with_idle_timeout(idle_timeout);
    }

    if ssh || ssh_ready {
        sandbox_options = sandbox_options.with_ssh_port();
    }

    let mut named_secrets = Vec::new();
    for secret_name in &modal_secrets {
        let secret = client
            .secrets()
            .from_name(secret_name, &environment, SecretFromNameOptions::default())
            .await?;
        named_secrets.push(secret);
    }

    let mut env_map = HashMap::new();
    for key in &local_secrets {
        let value = std::env::var(key)
            .with_context(|| format!("Missing env var for local secret '{}'", key))?;
        if value.trim().is_empty() {
            bail!("Local secret '{}' is empty", key);
        }
        env_map.insert(key.clone(), value);
    }

    if !env_map.is_empty() {
        sandbox_options = sandbox_options.with_env(env_map);
    }
    if !named_secrets.is_empty() {
        sandbox_options = sandbox_options.with_secrets(named_secrets);
    }

    let mut mounts = Vec::new();
    let mut upload_volume = None;
    let mut used_mounts = std::collections::HashSet::new();

    for vol_str in &volumes {
        let (vol_name, mount_path) = if let Some((name, path)) = vol_str.split_once(':') {
            if name.is_empty() {
                bail!("Volume name cannot be empty in '{}'", vol_str);
            }
            if path.is_empty() {
                bail!("Mount path cannot be empty for volume '{}'", name);
            }
            (name.to_string(), normalize_abs_path(path)?)
        } else {
            if vol_str.is_empty() {
                bail!("Volume name cannot be empty.");
            }
            if volumes.len() > 1 {
                bail!(
                    "Volume mount path required when multiple volumes are specified. Use NAME:/abs/path."
                );
            }
            (vol_str.clone(), workdir.clone())
        };

        if !used_mounts.insert(mount_path.clone()) {
            bail!(
                "Volume mount path '{}' specified more than once.",
                mount_path
            );
        }

        let volume = client
            .volumes()
            .from_name(
                &vol_name,
                &environment,
                VolumeFromNameOptions::create_if_missing().with_version(VolumeFsVersion::V2),
            )
            .await?;

        if mount_path == workdir {
            upload_volume = Some((volume.clone(), vol_name.clone()));
        }

        mounts.push(SandboxVolumeMount::new(volume.id(), mount_path));
    }

    let mut deferred_upload = None;
    if upload_cwd {
        if let Some((volume, vol_name)) = upload_volume {
            let cwd = cwd.as_ref().context("resolve current working directory")?;
            let options = UploadCollectOptions::default().allow_empty(true);
            let files = collect_upload_files_for_cwd(cwd, "", options).await?;
            let err_style = OutputStyle::stderr();
            if files.is_empty() {
                eprintln!(
                    "{}",
                    err_style.warning(&format!(
                        "Warning: no files found to upload from {}",
                        cwd.display()
                    ))
                );
            } else {
                client
                    .volumes()
                    .upload(
                        &volume,
                        files,
                        VolumeUploadOptions::overwrite().with_put_concurrency(put_concurrency),
                    )
                    .await?;
                eprintln!(
                    "{}",
                    err_style.success(&format!(
                        "Uploaded current directory to volume '{}'",
                        vol_name
                    ))
                );
            }
        } else {
            let cwd = cwd.as_ref().context("resolve current working directory")?;
            let options = UploadCollectOptions::default()
                .with_exclude_names(SANDBOX_UPLOAD_EXCLUDES.iter().copied())
                .allow_empty(true);
            let files = collect_upload_files_for_cwd(cwd, "", options).await?;
            let err_style = OutputStyle::stderr();
            if files.is_empty() {
                eprintln!(
                    "{}",
                    err_style.warning(&format!(
                        "Warning: no files found to upload from {}",
                        cwd.display()
                    ))
                );
            } else {
                deferred_upload = Some(files);
            }
        }
    }

    if !mounts.is_empty() {
        sandbox_options = sandbox_options.with_volumes(mounts);
    }

    let sandbox = client
        .sandboxes()
        .create(&app, &image, sandbox_options)
        .await?;

    println!("{}", sandbox.id());

    if let Some(files) = deferred_upload {
        let mut fs = client.sandboxes().filesystem(&sandbox).await?;
        let uploaded =
            upload_volume_files_to_sandbox(&mut fs, files, &workdir, put_concurrency).await?;
        let err_style = OutputStyle::stderr();
        eprintln!(
            "{}",
            err_style.success(&format!(
                "Uploaded {} files to sandbox at '{}'",
                uploaded, workdir
            ))
        );
    }

    // Set up git config when uploading a git repo
    if let Some(info) = &git_info
        && let Err(err) =
            setup_git_in_sandbox(&mut client, &sandbox, &workdir, info, has_github_token).await
    {
        let err_style = OutputStyle::stderr();
        eprintln!(
            "{}",
            err_style.warning(&format!("Warning: failed to set up git in sandbox: {err}"))
        );
    }

    // Execute --cmd if provided
    if let Some(cmd_str) = &cmd {
        let err_style = OutputStyle::stderr();
        eprintln!("{}", err_style.subtle(&format!("Running: {}", cmd_str)));

        match run_sandbox_cmd_streaming(&mut client, &sandbox, &workdir, cmd_str).await {
            Ok(0) => {
                eprintln!("{}", err_style.success("Command completed successfully"));
            }
            Ok(code) => {
                eprintln!(
                    "{}",
                    err_style.warning(&format!("Warning: command exited with code {}", code))
                );
            }
            Err(err) => {
                eprintln!(
                    "{}",
                    err_style.warning(&format!("Warning: command execution failed: {}", err))
                );
            }
        }
    }

    if ssh {
        let options = apply_ssh_sources(
            SandboxSshOptions::default(),
            &pub_key_sources,
            &local_secrets,
        )
        .await?;
        let keys = options.secret_keys.clone();
        let info = client
            .sandboxes()
            .start_ssh_tunnel(&sandbox, options)
            .await?;
        let host = info.host.clone();
        let port = info.port;
        let err_style = OutputStyle::stderr();
        if err_style.is_tty() {
            eprintln!("{}", err_style.kv("Host", &host));
            eprintln!("{}", err_style.kv("Port", port));
        } else {
            eprintln!("Host: {}", host);
            eprintln!("Port: {}", port);
        }
        let ssh_cmd = build_ssh_command(&host, port, &keys);
        let command = ssh_cmd.join(" ");
        if err_style.is_tty() {
            eprintln!("{}", err_style.kv("Command", command));
        } else {
            eprintln!("Command: {}", command);
        }
    } else if ssh_ready {
        let options = apply_ssh_sources(
            SandboxSshOptions::default(),
            &pub_key_sources,
            &local_secrets,
        )
        .await?;
        client
            .sandboxes()
            .prepare_ssh_tunnel(&sandbox, options)
            .await?;
        let err_style = OutputStyle::stderr();
        if err_style.is_tty() {
            eprintln!(
                "{}",
                err_style.success("SSH setup complete. Port 22 is enabled and sshd is running.")
            );
            eprintln!(
                "{}",
                err_style.kv("Next", format!("modalrs sandbox ssh {}", sandbox.id()))
            );
        } else {
            eprintln!("SSH setup complete. Port 22 is enabled and sshd is running.");
            eprintln!("To connect later, run:");
            eprintln!("  modalrs sandbox ssh {}", sandbox.id());
        }
    }

    Ok(())
}

fn has_github_token_secret(modal_secrets: &[String], local_secrets: &[String]) -> bool {
    modal_secrets
        .iter()
        .any(|name| name.eq_ignore_ascii_case("github"))
        || local_secrets
            .iter()
            .any(|name| name.eq_ignore_ascii_case("GITHUB_TOKEN"))
}

fn git_repo_info(root: &Path) -> Option<GitRepoInfo> {
    let inside = git_command_output(root, &["rev-parse", "--is-inside-work-tree"]);
    let has_git_dir = root.join(".git").exists();
    if inside.as_deref().map(str::trim) != Some("true") && !has_git_dir {
        return None;
    }

    Some(GitRepoInfo {
        user_name: git_command_output(root, &["config", "--get", "user.name"]),
        user_email: git_command_output(root, &["config", "--get", "user.email"]),
        default_branch: git_command_output(root, &["config", "--get", "init.defaultBranch"]),
    })
}

fn git_command_output(root: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if stdout.is_empty() {
        None
    } else {
        Some(stdout)
    }
}

async fn collect_upload_files_for_cwd(
    root: &Path,
    base_remote: &str,
    options: UploadCollectOptions,
) -> Result<Vec<VolumeUploadFile>> {
    let mut files = collect_upload_files_with_options(root, base_remote, options).await?;
    let materialized = match materialize_git_dir(root) {
        Ok(materialized) => materialized,
        Err(err) => {
            let err_style = OutputStyle::stderr();
            eprintln!(
                "{}",
                err_style.warning(&format!(
                    "Warning: failed to materialize linked git directory: {err}"
                ))
            );
            None
        }
    };

    if let Some(materialized) = materialized {
        let git_remote_path = join_remote(base_remote, ".git");
        files.retain(|file| file.path != git_remote_path);
        let git_files = collect_upload_files_with_options(
            materialized.path(),
            &git_remote_path,
            UploadCollectOptions::default().respect_gitignore(false),
        )
        .await?;
        files.extend(git_files);
    }

    Ok(files)
}

struct MaterializedGitDir {
    path: PathBuf,
}

impl MaterializedGitDir {
    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for MaterializedGitDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn materialize_git_dir(root: &Path) -> Result<Option<MaterializedGitDir>> {
    let git_file = root.join(".git");
    if !git_file.is_file() {
        return Ok(None);
    }

    let Some(gitdir) = parse_gitdir_file(&git_file)? else {
        return Ok(None);
    };
    let gitdir = if gitdir.is_absolute() {
        gitdir
    } else {
        root.join(gitdir)
    };

    if !gitdir.exists() {
        bail!("linked git directory '{}' does not exist", gitdir.display());
    }

    let common_dir = resolve_common_git_dir(&gitdir)?;
    if !common_dir.exists() {
        bail!(
            "linked git common directory '{}' does not exist",
            common_dir.display()
        );
    }

    let temp_dir = create_temp_dir("gitdir")?;
    copy_dir_recursive(&common_dir, &temp_dir)?;
    if gitdir != common_dir {
        copy_dir_recursive(&gitdir, &temp_dir)?;
    }

    let _ = std::fs::remove_file(temp_dir.join("commondir"));
    let _ = std::fs::remove_file(temp_dir.join("gitdir"));

    Ok(Some(MaterializedGitDir { path: temp_dir }))
}

fn parse_gitdir_file(path: &Path) -> Result<Option<PathBuf>> {
    let contents = std::fs::read_to_string(path)
        .with_context(|| format!("read gitdir file {}", path.display()))?;
    let line = contents.lines().next().unwrap_or("").trim();
    let Some(rest) = line.strip_prefix("gitdir:") else {
        return Ok(None);
    };
    let gitdir = rest.trim();
    if gitdir.is_empty() {
        return Ok(None);
    }
    Ok(Some(PathBuf::from(gitdir)))
}

fn resolve_common_git_dir(gitdir: &Path) -> Result<PathBuf> {
    let commondir_path = gitdir.join("commondir");
    if !commondir_path.is_file() {
        return Ok(gitdir.to_path_buf());
    }

    let contents = std::fs::read_to_string(&commondir_path)
        .with_context(|| format!("read commondir {}", commondir_path.display()))?;
    let commondir = contents.lines().next().unwrap_or("").trim();
    if commondir.is_empty() {
        return Ok(gitdir.to_path_buf());
    }

    let commondir_path = Path::new(commondir);
    if commondir_path.is_absolute() {
        Ok(commondir_path.to_path_buf())
    } else {
        Ok(gitdir.join(commondir_path))
    }
}

fn create_temp_dir(prefix: &str) -> Result<PathBuf> {
    let mut dir = std::env::temp_dir();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let pid = std::process::id();
    dir.push(format!("modalrs-{prefix}-{pid}-{nanos}"));
    std::fs::create_dir_all(&dir).with_context(|| format!("create temp dir {}", dir.display()))?;
    Ok(dir)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst).with_context(|| format!("create dir {}", dst.display()))?;
    for entry in std::fs::read_dir(src).with_context(|| format!("read dir {}", src.display()))? {
        let entry = entry.with_context(|| format!("read entry in {}", src.display()))?;
        let path = entry.path();
        let target = dst.join(entry.file_name());
        let file_type = entry
            .file_type()
            .with_context(|| format!("read file type {}", path.display()))?;
        if file_type.is_dir() {
            copy_dir_recursive(&path, &target)?;
        } else {
            std::fs::copy(&path, &target)
                .with_context(|| format!("copy {} -> {}", path.display(), target.display()))?;
        }
    }
    Ok(())
}

async fn setup_git_in_sandbox(
    client: &mut ModalClient,
    sandbox: &modal_rs::Sandbox,
    workdir: &str,
    info: &GitRepoInfo,
    setup_github_credentials: bool,
) -> Result<()> {
    let user_name = info
        .user_name
        .clone()
        .or_else(|| std::env::var("GIT_AUTHOR_NAME").ok())
        .or_else(|| std::env::var("GIT_COMMITTER_NAME").ok())
        .or_else(|| std::env::var("USER").ok())
        .unwrap_or_else(|| "modalrs".to_string());
    let user_email = info
        .user_email
        .clone()
        .or_else(|| std::env::var("GIT_AUTHOR_EMAIL").ok())
        .or_else(|| std::env::var("GIT_COMMITTER_EMAIL").ok())
        .or_else(|| std::env::var("EMAIL").ok())
        .unwrap_or_else(|| "modalrs@local".to_string());

    // Basic git config that's always needed when uploading a git repo
    let mut commands: Vec<Vec<String>> = vec![
        vec![
            "git".to_string(),
            "config".to_string(),
            "--global".to_string(),
            "user.name".to_string(),
            user_name,
        ],
        vec![
            "git".to_string(),
            "config".to_string(),
            "--global".to_string(),
            "user.email".to_string(),
            user_email,
        ],
        // Required for git 2.35.2+ to work with directories owned by different users
        vec![
            "git".to_string(),
            "config".to_string(),
            "--global".to_string(),
            "safe.directory".to_string(),
            "*".to_string(),
        ],
    ];

    // GitHub-specific config only when credentials are available
    if setup_github_credentials {
        let helper = "!f() { echo username=x-access-token; echo password=$GITHUB_TOKEN; }; f";
        commands.extend([
            vec![
                "git".to_string(),
                "config".to_string(),
                "--global".to_string(),
                "credential.https://github.com.helper".to_string(),
                helper.to_string(),
            ],
            vec![
                "git".to_string(),
                "config".to_string(),
                "--global".to_string(),
                "url.https://github.com/.insteadOf".to_string(),
                "git@github.com:".to_string(),
            ],
            vec![
                "git".to_string(),
                "config".to_string(),
                "--global".to_string(),
                "url.https://github.com/.insteadOf".to_string(),
                "ssh://git@github.com/".to_string(),
            ],
        ]);
    }

    if let Some(default_branch) = info.default_branch.clone() {
        commands.push(vec![
            "git".to_string(),
            "config".to_string(),
            "--global".to_string(),
            "init.defaultBranch".to_string(),
            default_branch,
        ]);
    }

    for command in commands {
        run_sandbox_command(client, sandbox, workdir, command).await?;
    }

    Ok(())
}

async fn run_sandbox_command(
    client: &mut ModalClient,
    sandbox: &modal_rs::Sandbox,
    workdir: &str,
    command: Vec<String>,
) -> Result<()> {
    let options = SandboxExecOptions::new(command.clone()).with_workdir(workdir.to_string());
    let result = client.sandboxes().exec(sandbox, options).await?;

    match result.exit_status {
        modal_rs::SandboxExecExitStatus::Code(0) => Ok(()),
        modal_rs::SandboxExecExitStatus::Code(code) => {
            let stderr = result
                .stderr
                .as_deref()
                .map(|data| String::from_utf8_lossy(data).trim().to_string())
                .unwrap_or_default();
            bail!(
                "command {:?} failed with exit code {}{}",
                command,
                code,
                if stderr.is_empty() {
                    "".to_string()
                } else {
                    format!(": {stderr}")
                }
            );
        }
        modal_rs::SandboxExecExitStatus::Signal(signal) => {
            bail!("command {:?} killed by signal {}", command, signal);
        }
    }
}

async fn resolve_sandbox_image(
    client: &mut ModalClient,
    environment: &str,
    image_arg: &str,
) -> Result<Image> {
    if let Some(kind) = AgentImageKind::parse(image_arg) {
        let app = ensure_image_builder_app(client, environment, DEFAULT_IMAGE_BUILDER_APP).await?;
        let image = resolve_agent_image(client, environment, &app, kind, true).await?;
        return Ok(image);
    }

    let image = client.image().from_id(image_arg).await?;
    Ok(image)
}

async fn id(env: Option<String>, sandbox_name: String, app: String) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;
    let sandbox = client
        .sandboxes()
        .from_name(&app, &sandbox_name, Some(&environment))
        .await?;
    println!("{}", sandbox.id());
    Ok(())
}

async fn list(env: Option<String>, app: Option<String>, json: bool) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let app_id = if let Some(app_name) = app {
        let app = client
            .app()
            .from_name(&app_name, &environment, AppOptions::default())
            .await?;
        Some(app.id)
    } else {
        None
    };

    let sandboxes = client
        .sandboxes()
        .list(SandboxListOptions {
            app_id,
            environment_name: Some(environment),
            include_finished: false,
            ..SandboxListOptions::default()
        })
        .await?;

    if json {
        let items: Vec<serde_json::Value> = sandboxes
            .iter()
            .map(|s| {
                serde_json::json!({
                    "id": s.id,
                    "name": s.name,
                    "created_at": s.created_at,
                    "app_id": s.app_id,
                    "image_id": s.image_id,
                    "timeout_secs": s.timeout_secs,
                    "idle_timeout_secs": s.idle_timeout_secs,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&items)?);
    } else {
        let style = OutputStyle::stdout();
        if sandboxes.is_empty() {
            println!("{}", style.subtle("No sandboxes found."));
            return Ok(());
        }
        if style.is_tty() {
            println!("{}", style.header_with_count("Sandboxes", sandboxes.len()));
            println!("{}", style.separator());
        }
        for sandbox in sandboxes {
            let name = sandbox.name.as_deref().unwrap_or(&sandbox.id);
            println!("{}", style.bullet(style.accent(name)));
        }
    }

    Ok(())
}

async fn terminate(
    env: Option<String>,
    app_name: Option<String>,
    sandbox_id: Option<String>,
    sandbox_name: Option<String>,
) -> Result<()> {
    if sandbox_id.is_none() && sandbox_name.is_none() {
        bail!("Either sandbox ID or --name must be provided");
    }

    let mut client = ModalClient::connect().await?;
    if let Some(sandbox_id) = &sandbox_id {
        let sandbox = client.sandboxes().from_id(sandbox_id).await?;
        client.sandboxes().terminate(&sandbox).await?;
        let style = OutputStyle::stdout();
        println!(
            "{}",
            style.success(&format!("Terminated sandbox {}", sandbox_id))
        );
        return Ok(());
    }

    let app_name = app_name.expect("app required when sandbox name is provided");
    let sandbox_name = sandbox_name.expect("sandbox name required");
    let environment = env_name(&mut client, env).await?;
    let sandbox = client
        .sandboxes()
        .from_name(&app_name, &sandbox_name, Some(&environment))
        .await?;
    client.sandboxes().terminate(&sandbox).await?;
    let style = OutputStyle::stdout();
    println!(
        "{}",
        style.success(&format!(
            "Terminated sandbox {} in app {}",
            sandbox_name, app_name
        ))
    );
    Ok(())
}

async fn logs(
    _env: Option<String>,
    sandbox_id: &str,
    timestamps: bool,
    follow: bool,
) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let sandbox = client.sandboxes().from_id(sandbox_id).await?;
    let mut last_entry_id: Option<String> = None;

    loop {
        let options = SandboxLogsOptions {
            file_descriptor: SandboxLogFileDescriptor::Unspecified,
            timeout_secs: 2.0,
            last_entry_id: last_entry_id.clone(),
        };

        let mut stream = client.sandboxes().logs(&sandbox, options).await?;
        let mut saw_entries = false;
        let mut reached_eof = false;

        while let Some(batch) = stream.next_batch().await? {
            if let Some(entry_id) = batch.entry_id {
                last_entry_id = Some(entry_id);
            }
            if batch.eof {
                reached_eof = true;
            }

            for entry in batch.entries {
                match entry.file_descriptor {
                    SandboxLogFileDescriptor::Info => continue,
                    SandboxLogFileDescriptor::Stderr => {
                        write_log(&mut std::io::stderr(), &entry, timestamps)?;
                    }
                    _ => {
                        write_log(&mut std::io::stdout(), &entry, timestamps)?;
                    }
                }
                saw_entries = true;
            }
        }

        if !follow || reached_eof {
            break;
        }

        if !saw_entries {
            sleep(Duration::from_millis(250)).await;
        }
    }

    Ok(())
}

fn write_log(
    writer: &mut dyn std::io::Write,
    entry: &modal_rs::SandboxLogEntry,
    timestamps: bool,
) -> Result<()> {
    if timestamps {
        let ts = entry
            .timestamp_ns
            .map(|ns| format!("{:.6}", ns as f64 / 1_000_000_000.0))
            .unwrap_or_else(|| format!("{:.3}", entry.timestamp));
        write!(writer, "[{}] ", ts)?;
    }
    write!(writer, "{}", entry.message)?;
    writer.flush()?;
    Ok(())
}

fn dedupe_strings(values: &[String]) -> Vec<String> {
    let mut output = Vec::new();
    for value in values {
        if !output.iter().any(|existing| existing == value) {
            output.push(value.clone());
        }
    }
    output
}

async fn apply_ssh_sources(
    mut options: SandboxSshOptions,
    pub_key_sources: &[String],
    secret_keys: &[String],
) -> Result<SandboxSshOptions> {
    if !pub_key_sources.is_empty() {
        options = options.with_public_key_sources(pub_key_sources).await?;
    }
    let keys = dedupe_strings(secret_keys);
    if !keys.is_empty() {
        options = options.with_secret_keys(keys);
    }
    Ok(options)
}

fn build_ssh_command(host: &str, port: u32, secret_keys: &[String]) -> Vec<String> {
    let mut cmd = vec![
        "ssh".to_string(),
        "-o".to_string(),
        "StrictHostKeyChecking=accept-new".to_string(),
    ];
    for key in secret_keys {
        cmd.push("-o".to_string());
        cmd.push(format!("SendEnv={}", key));
    }
    cmd.push(format!("root@{}", host));
    cmd.push("-p".to_string());
    cmd.push(port.to_string());
    cmd
}

async fn tunnels(sandbox_id: &str, json: bool) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let sandbox = client.sandboxes().from_id(sandbox_id).await?;
    // Default timeout of 2.0s to fetch tunnels
    let tunnels_map = client.sandboxes().tunnels(&sandbox, 2.0).await?;

    if json {
        let items: Vec<serde_json::Value> = tunnels_map
            .values()
            .map(|t| {
                serde_json::json!({
                    "container_port": t.container_port,
                    "host": t.host,
                    "port": t.port,
                    "unencrypted_host": t.unencrypted_host,
                    "unencrypted_port": t.unencrypted_port,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&items)?);
    } else {
        let style = OutputStyle::stdout();
        if tunnels_map.is_empty() {
            println!("{}", style.subtle("No tunnels found."));
            return Ok(());
        }

        // Simple table output
        if style.is_tty() {
            println!("{}", style.header_with_count("Tunnels", tunnels_map.len()));
            println!("{}", style.separator());
        }
        println!(
            "{:<15} {:<30} {:<10} {:<30} {:<10}",
            "CONTAINER PORT", "HOST", "PORT", "UNENCRYPTED HOST", "UNENCRYPTED PORT"
        );

        // Sort by container port for consistent output
        let mut tunnels: Vec<_> = tunnels_map.values().collect();
        tunnels.sort_by_key(|t| t.container_port);

        for t in tunnels {
            println!(
                "{:<15} {:<30} {:<10} {:<30} {:<10}",
                t.container_port,
                t.host,
                t.port,
                t.unencrypted_host.as_deref().unwrap_or("-"),
                t.unencrypted_port
                    .map(|p| p.to_string())
                    .unwrap_or_else(|| "-".to_string())
            );
        }
    }

    Ok(())
}

async fn wait(_env: Option<String>, sandbox_id: &str, timeout: Option<u32>) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let sandbox = client.sandboxes().from_id(sandbox_id).await?;
    let result = client
        .sandboxes()
        .wait(&sandbox, timeout.map(|t| t as f32))
        .await?;

    if result.exit_code == 0 && result.status == "Success" {
        let style = OutputStyle::stdout();
        println!("{}", style.success("Sandbox exited successfully"));
        return Ok(());
    }

    if result.exit_code != 0 {
        if let Some(exception) = result.exception {
            let err_style = OutputStyle::stderr();
            eprintln!("{}", err_style.error(&exception));
        }
        let err_style = OutputStyle::stderr();
        eprintln!(
            "{}",
            err_style.error(&format!(
                "Sandbox exited with code {} ({})",
                result.exit_code, result.status
            ))
        );
        std::process::exit(result.exit_code);
    }

    if let Some(exception) = result.exception {
        bail!(
            "Sandbox finished with status {}: {}",
            result.status,
            exception
        );
    }
    bail!("Sandbox finished with status {}", result.status)
}

async fn ssh(
    sandbox_id: &str,
    pub_key_sources: &[String],
    secret_key: Vec<String>,
    connect: bool,
    timeout: u32,
    tunnel_timeout: f32,
    retries: u32,
) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let sandbox = client.sandboxes().from_id(sandbox_id).await?;

    let options = SandboxSshOptions::default()
        .with_timeout(timeout)
        .with_tunnel_timeout(tunnel_timeout)
        .with_retries(retries);
    let options = apply_ssh_sources(options, pub_key_sources, &secret_key).await?;
    let keys = options.secret_keys.clone();

    if !pub_key_sources.is_empty() || !keys.is_empty() {
        client
            .sandboxes()
            .prepare_ssh_tunnel(&sandbox, options.clone())
            .await?;
    }

    let info = client
        .sandboxes()
        .get_ssh_tunnel_info(&sandbox, options)
        .await?;
    let host = info.host.clone();
    let port = info.port;
    let style = OutputStyle::stdout();
    if style.is_tty() {
        println!("{}", style.kv("Host", &host));
        println!("{}", style.kv("Port", port));
    } else {
        println!("Host: {}", host);
        println!("Port: {}", port);
    }
    let ssh_cmd = build_ssh_command(&host, port, &keys);
    let command = ssh_cmd.join(" ");
    if style.is_tty() {
        println!("{}", style.kv("Command", command));
    } else {
        println!("Command: {}", command);
    }

    if connect {
        use std::process::Command;
        let status = Command::new(&ssh_cmd[0])
            .args(&ssh_cmd[1..])
            .status()
            .context("failed to run ssh")?;
        if !status.success() {
            bail!("SSH connection failed");
        }
    }
    Ok(())
}

async fn exec(sandbox_id: &str, command: Vec<String>, _pty: bool) -> Result<()> {
    if command.is_empty() {
        bail!("No command specified");
    }

    let mut client = ModalClient::connect().await?;
    let sandbox = client.sandboxes().from_id(sandbox_id).await?;

    let options = SandboxExecOptions::new(command);
    let result = client.sandboxes().exec(&sandbox, options).await?;

    if let Some(stdout) = &result.stdout {
        std::io::Write::write_all(&mut std::io::stdout(), stdout)?;
    }
    if let Some(stderr) = &result.stderr {
        std::io::Write::write_all(&mut std::io::stderr(), stderr)?;
    }

    match result.exit_status {
        modal_rs::SandboxExecExitStatus::Code(0) => Ok(()),
        modal_rs::SandboxExecExitStatus::Code(code) => {
            std::process::exit(code);
        }
        modal_rs::SandboxExecExitStatus::Signal(signal) => {
            bail!("Command killed by signal {}", signal);
        }
    }
}

async fn ls(sandbox_id: &str, path: &str) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let mut fs = sandbox_filesystem(&mut client, sandbox_id).await?;
    let entries = fs.ls(path).await?;
    for entry in entries {
        println!("{}", entry);
    }
    Ok(())
}

async fn mkdir(sandbox_id: &str, path: &str, parents: bool) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let mut fs = sandbox_filesystem(&mut client, sandbox_id).await?;
    fs.mkdir(path, parents).await?;
    let style = OutputStyle::stdout();
    println!(
        "{}",
        style.success(&format!("Created directory '{}'", path))
    );
    Ok(())
}

async fn rm(sandbox_id: &str, path: &str, recursive: bool) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let mut fs = sandbox_filesystem(&mut client, sandbox_id).await?;
    fs.rm(path, recursive).await?;
    let style = OutputStyle::stdout();
    println!("{}", style.success(&format!("Removed '{}'", path)));
    Ok(())
}

async fn put(
    sandbox_id: &str,
    local_path: &str,
    remote_path: Option<&str>,
    force: bool,
    concurrency: usize,
) -> Result<()> {
    let local = Path::new(local_path);
    if !local.exists() {
        bail!("Local path '{}' does not exist", local_path);
    }

    let remote_path = resolve_put_remote_path(local, remote_path)?;

    let mut client = ModalClient::connect().await?;
    let mut fs = sandbox_filesystem(&mut client, sandbox_id).await?;

    if local.is_dir() {
        upload_directory(&mut fs, local, &remote_path, force, concurrency).await?;
    } else {
        let remote_path = remote_path.trim_end_matches('/').to_string();
        upload_file(&mut fs, local, &remote_path, force).await?;
    }

    let style = OutputStyle::stdout();
    println!(
        "{}",
        style.success(&format!(
            "Uploaded '{}' to sandbox {}",
            local.display(),
            sandbox_id
        ))
    );
    Ok(())
}

async fn get(
    sandbox_id: &str,
    remote_path: &str,
    local_destination: Option<&str>,
    recursive: bool,
    force: bool,
) -> Result<()> {
    if local_destination == Some("-") && recursive {
        bail!("--recursive cannot be used with stdout output.");
    }

    let mut client = ModalClient::connect().await?;
    let mut fs = sandbox_filesystem(&mut client, sandbox_id).await?;

    match fs.open(remote_path, "r").await {
        Ok(mut file) => {
            if local_destination == Some("-") {
                let mut stdout = io::stdout();
                download_file_to_writer(&mut file, &mut stdout).await?;
                file.close().await?;
                return Ok(());
            }

            let dest = match local_destination {
                Some(dest) => PathBuf::from(dest),
                None => PathBuf::from(remote_basename(remote_path)),
            };

            if dest.exists() && !force {
                bail!(
                    "File '{}' already exists. Use --force to overwrite.",
                    dest.display()
                );
            }

            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("Failed to create directory {}", parent.display()))?;
            }

            let mut output = std::fs::File::create(&dest)
                .with_context(|| format!("Failed to create file: {}", dest.display()))?;
            download_file_to_writer(&mut file, &mut output).await?;
            output.flush()?;
            file.close().await?;
            let style = OutputStyle::stdout();
            println!(
                "{}",
                style.success(&format!("Downloaded to '{}'", dest.display()))
            );
        }
        Err(modal_rs::Error::SandboxFilesystem {
            code: SystemErrorCode::Isdir,
            ..
        }) => {
            if !recursive {
                bail!(
                    "Remote path '{}' is a directory. Use --recursive to download.",
                    remote_path
                );
            }
            let local_root = match local_destination {
                Some(dest) => PathBuf::from(dest),
                None => std::env::current_dir()?.join(remote_basename(remote_path)),
            };
            download_directory(&mut fs, remote_path, &local_root, force).await?;
            let style = OutputStyle::stdout();
            println!(
                "{}",
                style.success(&format!(
                    "Downloaded directory to '{}'",
                    local_root.display()
                ))
            );
        }
        Err(err) => return Err(err.into()),
    }

    Ok(())
}

async fn cp(src: &str, dst: &str, recursive: bool, force: bool, concurrency: usize) -> Result<()> {
    let src = parse_cp_endpoint(src)?;
    let dst = parse_cp_endpoint(dst)?;

    match (src, dst) {
        (CpEndpoint::Local(local), CpEndpoint::Remote { sandbox_id, path }) => {
            put(
                &sandbox_id,
                local.to_str().unwrap_or_default(),
                Some(&path),
                force,
                concurrency,
            )
            .await
        }
        (CpEndpoint::Remote { sandbox_id, path }, CpEndpoint::Local(local)) => {
            get(
                &sandbox_id,
                &path,
                Some(local.to_str().unwrap_or_default()),
                recursive,
                force,
            )
            .await
        }
        _ => bail!("cp requires exactly one remote path of the form SANDBOX_ID:/abs/path"),
    }
}

async fn sandbox_filesystem(
    client: &mut ModalClient,
    sandbox_id: &str,
) -> Result<SandboxFilesystem> {
    let sandbox = client.sandboxes().from_id(sandbox_id).await?;
    client
        .sandboxes()
        .filesystem(&sandbox)
        .await
        .map_err(Into::into)
}

async fn upload_volume_files_to_sandbox(
    fs: &mut SandboxFilesystem,
    files: Vec<VolumeUploadFile>,
    remote_root: &str,
    concurrency: usize,
) -> Result<usize> {
    if files.is_empty() {
        return Ok(0);
    }

    let remote_root = normalize_remote_dir(remote_root);
    ensure_remote_dir(fs, &remote_root).await?;

    let mut dirs = std::collections::HashSet::new();
    dirs.insert(remote_root.clone());
    for file in &files {
        let remote_path = sandbox_upload_path(&remote_root, &file.path);
        if let Some(parent) = remote_parent(&remote_path) {
            dirs.insert(parent);
        }
    }

    for dir in dirs {
        ensure_remote_dir(fs, &dir).await?;
    }

    let fs_template = fs.clone();
    let concurrency = concurrency.max(1);
    let file_count = files.len();
    let results: Vec<Result<()>> = stream::iter(files.into_iter().map(|file| {
        let remote_path = sandbox_upload_path(&remote_root, &file.path);
        let mut fs = fs_template.clone();
        async move { upload_bytes(&mut fs, &remote_path, &file.data).await }
    }))
    .buffer_unordered(concurrency)
    .collect()
    .await;

    for result in results {
        result?;
    }

    Ok(file_count)
}

async fn upload_bytes(fs: &mut SandboxFilesystem, remote_path: &str, data: &[u8]) -> Result<()> {
    let mut remote_file = fs
        .open(remote_path, "w")
        .await
        .with_context(|| format!("Failed to open '{}' for writing", remote_path))?;

    for chunk in data.chunks(SANDBOX_FS_CHUNK_SIZE) {
        remote_file
            .write(chunk)
            .await
            .with_context(|| format!("Failed to write to '{}'", remote_path))?;
    }

    remote_file
        .flush()
        .await
        .with_context(|| format!("Failed to flush '{}'", remote_path))?;
    remote_file
        .close()
        .await
        .with_context(|| format!("Failed to close '{}'", remote_path))?;
    Ok(())
}

fn sandbox_upload_path(remote_root: &str, local_path: &str) -> String {
    // Treat absolute local paths as relative to the remote root.
    join_remote(remote_root, local_path)
}

async fn upload_directory(
    fs: &mut SandboxFilesystem,
    local_root: &Path,
    remote_root: &str,
    force: bool,
    concurrency: usize,
) -> Result<()> {
    let files = collect_local_files(local_root)?;
    let remote_root = normalize_remote_dir(remote_root);

    ensure_remote_dir(fs, &remote_root).await?;

    let mut dirs = std::collections::HashSet::new();
    dirs.insert(remote_root.clone());
    for (_, rel) in &files {
        let remote_path = join_remote(&remote_root, rel);
        if let Some(parent) = remote_parent(&remote_path) {
            dirs.insert(parent);
        }
    }

    for dir in dirs {
        ensure_remote_dir(fs, &dir).await?;
    }

    let fs_template = fs.clone();
    let concurrency = concurrency.max(1);
    let results: Vec<Result<()>> = stream::iter(files.into_iter().map(|(local_path, rel)| {
        let remote_path = join_remote(&remote_root, &rel);
        let mut fs = fs_template.clone();
        async move { upload_file(&mut fs, &local_path, &remote_path, force).await }
    }))
    .buffer_unordered(concurrency)
    .collect()
    .await;

    for result in results {
        result?;
    }

    Ok(())
}

async fn upload_file(
    fs: &mut SandboxFilesystem,
    local_path: &Path,
    remote_path: &str,
    force: bool,
) -> Result<()> {
    if !force {
        match fs.open(remote_path, "r").await {
            Ok(mut file) => {
                file.close().await?;
                bail!(
                    "Remote file '{}' already exists. Use --force to overwrite.",
                    remote_path
                );
            }
            Err(modal_rs::Error::SandboxFilesystem {
                code: SystemErrorCode::Noent,
                ..
            }) => {}
            Err(modal_rs::Error::SandboxFilesystem {
                code: SystemErrorCode::Isdir,
                ..
            }) => {
                bail!("Remote path '{}' is a directory.", remote_path);
            }
            Err(err) => return Err(err.into()),
        }
    }

    let mut remote_file = fs.open(remote_path, "w").await?;
    let mut local_file = tokio::fs::File::open(local_path)
        .await
        .with_context(|| format!("Failed to open file {}", local_path.display()))?;
    let mut buffer = vec![0u8; SANDBOX_FS_CHUNK_SIZE];

    loop {
        let read = local_file.read(&mut buffer).await?;
        if read == 0 {
            break;
        }
        remote_file.write(&buffer[..read]).await?;
    }

    remote_file.flush().await?;
    remote_file.close().await?;
    Ok(())
}

async fn download_directory(
    fs: &mut SandboxFilesystem,
    remote_root: &str,
    local_root: &Path,
    force: bool,
) -> Result<()> {
    let remote_root = normalize_remote_dir(remote_root);

    if local_root.exists() && !local_root.is_dir() {
        bail!(
            "Local destination '{}' is not a directory.",
            local_root.display()
        );
    }

    if !local_root.exists() {
        std::fs::create_dir_all(local_root).with_context(|| {
            format!(
                "Failed to create local destination directory {}",
                local_root.display()
            )
        })?;
    }

    let mut pending = vec![remote_root.clone()];
    while let Some(dir) = pending.pop() {
        let entries = fs.ls(&dir).await?;
        for entry in entries {
            let child = modal_rs::sandbox_filesystem::join_ls_entry(&dir, &entry);
            match fs.open(&child, "r").await {
                Ok(mut file) => {
                    let relative = relative_remote_path(&remote_root, &child);
                    if relative.is_empty() {
                        file.close().await?;
                        continue;
                    }

                    let local_path = local_root.join(&relative);
                    if local_path.exists() && !force {
                        bail!(
                            "File '{}' already exists. Use --force to overwrite.",
                            local_path.display()
                        );
                    }

                    if let Some(parent) = local_path.parent() {
                        std::fs::create_dir_all(parent).with_context(|| {
                            format!("Failed to create directory {}", parent.display())
                        })?;
                    }

                    let mut output = std::fs::File::create(&local_path).with_context(|| {
                        format!("Failed to create file: {}", local_path.display())
                    })?;
                    download_file_to_writer(&mut file, &mut output).await?;
                    output.flush()?;
                    file.close().await?;
                }
                Err(modal_rs::Error::SandboxFilesystem {
                    code: SystemErrorCode::Isdir,
                    ..
                }) => {
                    let relative = relative_remote_path(&remote_root, &child);
                    if !relative.is_empty() {
                        let local_dir = local_root.join(&relative);
                        if local_dir.exists() && !local_dir.is_dir() {
                            bail!(
                                "Local path '{}' exists and is not a directory.",
                                local_dir.display()
                            );
                        }
                        if !local_dir.exists() {
                            std::fs::create_dir_all(&local_dir).with_context(|| {
                                format!("Failed to create directory {}", local_dir.display())
                            })?;
                        }
                    }
                    pending.push(child);
                }
                Err(err) => return Err(err.into()),
            }
        }
    }

    Ok(())
}

async fn download_file_to_writer(
    file: &mut modal_rs::SandboxFile,
    writer: &mut dyn Write,
) -> Result<()> {
    loop {
        let chunk = file.read(Some(SANDBOX_FS_CHUNK_SIZE as u32)).await?;
        if chunk.is_empty() {
            break;
        }
        writer.write_all(&chunk)?;
    }
    writer.flush()?;
    Ok(())
}

fn normalize_abs_path(path: &str) -> Result<String> {
    if path.trim().is_empty() {
        bail!("Path cannot be empty.");
    }
    if !path.starts_with('/') {
        bail!("Path must be absolute: '{}'", path);
    }

    let mut parts = Vec::new();
    for part in path.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            if parts.is_empty() {
                bail!("Path must be absolute without leading '..': '{}'", path);
            }
            parts.pop();
            continue;
        }
        parts.push(part);
    }

    if parts.is_empty() {
        return Ok("/".to_string());
    }

    Ok(format!("/{}", parts.join("/")))
}

fn resolve_put_remote_path(local: &Path, remote_path: Option<&str>) -> Result<String> {
    let local_name = local_basename(local);
    let mut remote = match remote_path {
        Some(path) if path.ends_with('/') => format!("{}{}", path, local_name),
        Some(path) => path.to_string(),
        None => format!("/{}", local_name),
    };

    if local.is_dir() && !remote.ends_with('/') {
        remote.push('/');
    }
    Ok(remote)
}

fn local_basename(path: &Path) -> String {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .or_else(|| {
            path.components()
                .next_back()
                .and_then(|c| c.as_os_str().to_str())
        })
        .unwrap_or("upload");
    if name.is_empty() || name == "/" {
        "upload".to_string()
    } else {
        name.to_string()
    }
}

fn remote_basename(remote_path: &str) -> String {
    let trimmed = remote_path.trim_end_matches('/');
    let name = trimmed.rsplit('/').next().unwrap_or("");
    if name.is_empty() {
        "download".to_string()
    } else {
        name.to_string()
    }
}

fn normalize_remote_dir(path: &str) -> String {
    if path == "/" {
        "/".to_string()
    } else {
        path.trim_end_matches('/').to_string()
    }
}

fn join_remote(base: &str, rel: &str) -> String {
    if base.is_empty() {
        return rel.to_string();
    }
    if base == "/" {
        return format!("/{}", rel.trim_start_matches('/'));
    }
    format!(
        "{}/{}",
        base.trim_end_matches('/'),
        rel.trim_start_matches('/')
    )
}

fn remote_parent(path: &str) -> Option<String> {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() || trimmed == "/" {
        return None;
    }
    let (parent, _) = trimmed.rsplit_once('/')?;
    if parent.is_empty() {
        Some("/".to_string())
    } else {
        Some(parent.to_string())
    }
}

async fn ensure_remote_dir(fs: &mut SandboxFilesystem, path: &str) -> Result<()> {
    if path.trim().is_empty() {
        return Ok(());
    }
    match fs.mkdir(path, true).await {
        Ok(()) => Ok(()),
        Err(modal_rs::Error::SandboxFilesystem {
            code: SystemErrorCode::Exist,
            ..
        }) => Ok(()),
        Err(err) => Err(err.into()),
    }
}

fn relative_remote_path(remote_root: &str, full_path: &str) -> String {
    if remote_root == "/" {
        return full_path.trim_start_matches('/').to_string();
    }

    let stripped = full_path.strip_prefix(remote_root).unwrap_or(full_path);
    stripped.trim_start_matches('/').to_string()
}

fn collect_local_files(root: &Path) -> Result<Vec<(PathBuf, String)>> {
    let walker = WalkBuilder::new(root)
        .hidden(false)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .ignore(false)
        .parents(true)
        .build();

    let mut files = Vec::new();
    for result in walker {
        let entry = result.context("walk directory")?;
        if entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
            continue;
        }
        let path = entry.into_path();
        let rel = path
            .strip_prefix(root)
            .with_context(|| format!("path {} is not under {}", path.display(), root.display()))?;
        let rel = rel.to_slash_lossy().into_owned();
        files.push((path, rel));
    }

    if files.is_empty() {
        bail!("No files found to upload in {}", root.display());
    }

    Ok(files)
}

enum CpEndpoint {
    Local(PathBuf),
    Remote { sandbox_id: String, path: String },
}

fn parse_cp_endpoint(raw: &str) -> Result<CpEndpoint> {
    if let Some((sandbox_id, path)) = raw.split_once(':')
        && path.starts_with('/')
    {
        if sandbox_id.trim().is_empty() {
            bail!("Sandbox ID cannot be empty in '{}'", raw);
        }
        return Ok(CpEndpoint::Remote {
            sandbox_id: sandbox_id.to_string(),
            path: path.to_string(),
        });
    }
    Ok(CpEndpoint::Local(PathBuf::from(raw)))
}

#[cfg(test)]
mod tests {
    use super::{
        SANDBOX_UPLOAD_EXCLUDES, collect_upload_files_for_cwd, normalize_abs_path,
        sandbox_upload_path,
    };
    use crate::commands::helpers::{UploadCollectOptions, collect_upload_files_with_options};
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn create_temp_dir(prefix: &str) -> PathBuf {
        let mut dir = std::env::temp_dir();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let pid = std::process::id();
        dir.push(format!("modalrs-{prefix}-{pid}-{nanos}"));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn write_file(path: &Path, contents: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent dir");
        }
        std::fs::write(path, contents).expect("write file");
    }

    #[test]
    fn normalize_abs_path_accepts_absolute() {
        assert_eq!(normalize_abs_path("/workdir").unwrap(), "/workdir");
        assert_eq!(normalize_abs_path("/workdir/").unwrap(), "/workdir");
        assert_eq!(normalize_abs_path("/a/./b").unwrap(), "/a/b");
        assert_eq!(normalize_abs_path("/a//b///").unwrap(), "/a/b");
        assert_eq!(normalize_abs_path("/a/../b").unwrap(), "/b");
        assert_eq!(normalize_abs_path("/").unwrap(), "/");
    }

    #[test]
    fn normalize_abs_path_rejects_relative() {
        assert!(normalize_abs_path("workdir/").is_err());
        assert!(normalize_abs_path("workdir").is_err());
    }

    #[test]
    fn normalize_abs_path_rejects_traversal_from_root() {
        assert!(normalize_abs_path("/../b").is_err());
    }

    #[test]
    fn sandbox_upload_path_preserves_remote_root() {
        assert_eq!(
            sandbox_upload_path("/workdir", "file.txt"),
            "/workdir/file.txt"
        );
        assert_eq!(
            sandbox_upload_path("/workdir/", "/file.txt"),
            "/workdir/file.txt"
        );
        assert_eq!(sandbox_upload_path("/", "file.txt"), "/file.txt");
        assert_eq!(sandbox_upload_path("/", "/file.txt"), "/file.txt");
    }

    #[tokio::test]
    async fn sandbox_upload_excludes_target_but_includes_git_dir() {
        let root = create_temp_dir("sandbox-upload-cwd");
        write_file(&root.join(".gitignore"), "ignored.log\n");
        write_file(&root.join(".git/HEAD"), "ref: refs/heads/main\n");
        write_file(&root.join("target/ignored.txt"), "ignored");
        write_file(&root.join("ignored.log"), "ignored");
        write_file(&root.join("keep.txt"), "keep");

        let options = UploadCollectOptions::default()
            .with_exclude_names(SANDBOX_UPLOAD_EXCLUDES.iter().copied());
        let files = collect_upload_files_with_options(&root, "", options)
            .await
            .expect("files");

        let mut paths: Vec<String> = files
            .iter()
            .map(|file| file.path.replace('\\', "/"))
            .collect();
        paths.sort();

        assert!(paths.contains(&".git/HEAD".to_string()));
        assert!(paths.contains(&"keep.txt".to_string()));
        assert!(!paths.contains(&"target/ignored.txt".to_string()));
        assert!(!paths.contains(&"ignored.log".to_string()));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn sandbox_upload_materializes_linked_git_dir() {
        if Command::new("git").arg("--version").output().is_err() {
            return;
        }

        let repo = create_temp_dir("sandbox-upload-repo");
        let status = Command::new("git")
            .arg("init")
            .arg(&repo)
            .status()
            .expect("git init");
        assert!(status.success(), "git init failed");
        write_file(&repo.join("file.txt"), "hello");
        let status = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .arg("add")
            .arg(".")
            .status()
            .expect("git add");
        assert!(status.success(), "git add failed");
        let status = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["-c", "user.name=Test User"])
            .args(["-c", "user.email=test@example.com"])
            .args(["commit", "-m", "init"])
            .status()
            .expect("git commit");
        assert!(status.success(), "git commit failed");

        let worktree = create_temp_dir("sandbox-upload-worktree");
        let status = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .arg("worktree")
            .arg("add")
            .arg(&worktree)
            .status()
            .expect("git worktree add");
        assert!(status.success(), "git worktree add failed");
        write_file(&worktree.join("file.txt"), "hello world");

        let options = UploadCollectOptions::default()
            .with_exclude_names(SANDBOX_UPLOAD_EXCLUDES.iter().copied());
        let files = collect_upload_files_for_cwd(&worktree, "", options)
            .await
            .expect("collect files");

        let sandbox_root = create_temp_dir("sandbox-upload-materialized");
        for file in files {
            let rel = file.path.trim_start_matches('/');
            let dest = sandbox_root.join(rel);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent).expect("create parent");
            }
            std::fs::write(&dest, &file.data).expect("write file");
        }

        let status = Command::new("git")
            .arg("-C")
            .arg(&sandbox_root)
            .arg("status")
            .arg("--porcelain")
            .output()
            .expect("git status");
        assert!(
            status.status.success(),
            "git status failed: {}",
            String::from_utf8_lossy(&status.stderr)
        );
        let stdout = String::from_utf8_lossy(&status.stdout);
        assert!(stdout.contains("file.txt"));

        let _ = std::fs::remove_dir_all(&sandbox_root);
        let _ = std::fs::remove_dir_all(&worktree);
        let _ = std::fs::remove_dir_all(&repo);
    }
}
