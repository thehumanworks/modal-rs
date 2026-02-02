use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use modal_rs::{
    AppOptions, ModalClient, SandboxExecOptions, SandboxListOptions, SandboxLogFileDescriptor,
    SandboxLogsOptions, SandboxOptions, SandboxSshOptions, SandboxVolumeMount,
    SecretFromNameOptions, VolumeFromNameOptions, VolumeFsVersion, VolumeUploadOptions,
};
use std::collections::HashMap;
use tokio::time::{Duration, sleep};

use crate::commands::{env_name, helpers::collect_upload_files};

pub(crate) fn default_put_concurrency() -> usize {
    std::cmp::max(num_cpus::get(), 32)
}

#[derive(Args)]
pub struct SandboxArgs {
    #[command(subcommand)]
    pub command: SandboxCommands,
}

#[derive(Subcommand)]
pub enum SandboxCommands {
    /// Create a sandbox
    Create {
        #[arg(help = "Sandbox name")]
        name: Option<String>,
        #[arg(
            long,
            help = "Volume to mount (name or name:path). Can be specified multiple times."
        )]
        volume: Vec<String>,
        #[arg(long = "modal-secret", help = "Attach named Modal secret")]
        modal_secret: Vec<String>,
        #[arg(
            long = "local-secret",
            help = "Read KEY from local env and attach as an ephemeral secret"
        )]
        local_secret: Vec<String>,
        #[arg(long, help = "Start sshd and print SSH connection info")]
        ssh: bool,
        #[arg(long, help = "App name", default_value = "modalrs")]
        app: String,
        #[arg(long, help = "Image ID")]
        image: Option<String>,
        #[arg(
            long,
            default_value = "/workdir",
            help = "Working directory / mount path"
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
        #[arg(long, help = "Upload current directory to volume")]
        upload_cwd: bool,
        #[arg(
            long,
            default_value_t = default_put_concurrency(),
            help = "Parallel upload concurrency"
        )]
        put_concurrency: usize,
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
    /// Start sshd in a sandbox and print connection info.
    Ssh {
        #[arg(help = "Sandbox ID")]
        sandbox_id: String,
        #[arg(long = "secret-key", help = "Env keys to export in SSH sessions")]
        secret_key: Vec<String>,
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
}

pub async fn run(args: SandboxArgs, env: Option<String>) -> Result<()> {
    match args.command {
        SandboxCommands::Create {
            name,
            volume,
            modal_secret,
            local_secret,
            ssh,
            app,
            image,
            workdir,
            port,
            port_plain,
            timeout,
            idle_timeout,
            upload_cwd,
            put_concurrency,
        } => {
            create(CreateParams {
                env,
                name,
                volumes: volume,
                modal_secrets: modal_secret,
                local_secrets: local_secret,
                ssh,
                app_name: app,
                image_id: image,
                workdir,
                encrypted_ports: port,
                unencrypted_ports: port_plain,
                timeout,
                idle_timeout,
                upload_cwd,
                put_concurrency,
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
            secret_key,
            timeout,
            tunnel_timeout,
            retries,
        } => ssh(&sandbox_id, secret_key, timeout, tunnel_timeout, retries).await,
        SandboxCommands::Tunnels { sandbox_id, json } => tunnels(&sandbox_id, json).await,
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
    app_name: String,
    image_id: Option<String>,
    workdir: String,
    encrypted_ports: Vec<u16>,
    unencrypted_ports: Vec<u16>,
    timeout: u32,
    idle_timeout: Option<u32>,
    upload_cwd: bool,
    put_concurrency: usize,
}

async fn create(params: CreateParams) -> Result<()> {
    let CreateParams {
        env,
        name,
        volumes,
        modal_secrets,
        local_secrets,
        ssh,
        app_name,
        image_id,
        workdir,
        encrypted_ports,
        unencrypted_ports,
        timeout,
        idle_timeout,
        upload_cwd,
        put_concurrency,
    } = params;
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let app = client
        .app()
        .from_name(&app_name, &environment, AppOptions::create_if_missing())
        .await?;

    let image_id_str = image_id.as_deref().unwrap_or(DEFAULT_IMAGE_ID);
    let image = client.image().from_id(image_id_str).await?;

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

    if ssh {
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

    for vol_str in &volumes {
        let (vol_name, mount_path) = if let Some((name, path)) = vol_str.split_once(':') {
            if name.is_empty() {
                bail!("Volume name cannot be empty in '{}'", vol_str);
            }
            if path.is_empty() {
                bail!("Mount path cannot be empty for volume '{}'", name);
            }
            if !path.starts_with('/') {
                bail!("Mount path must be absolute: '{}'", path);
            }
            (name.to_string(), path.to_string())
        } else {
            if vol_str.is_empty() {
                bail!("Volume name cannot be empty.");
            }
            // Backward compatibility: if single volume and no path, use workdir
            if volumes.len() == 1 {
                (vol_str.clone(), workdir.clone())
            } else {
                (vol_str.clone(), format!("/mnt/{}", vol_str))
            }
        };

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

    if upload_cwd {
        if let Some((volume, vol_name)) = upload_volume {
            let cwd = std::env::current_dir().context("resolve current working directory")?;
            let files = collect_upload_files(&cwd, "").await?;
            client
                .volumes()
                .upload(
                    &volume,
                    files,
                    VolumeUploadOptions::overwrite().with_put_concurrency(put_concurrency),
                )
                .await?;
            eprintln!("Uploaded current directory to volume '{}'", vol_name);
        } else {
            eprintln!(
                "Warning: --upload-cwd specified but no volume mounted at workdir '{}'. Skipping upload.",
                workdir
            );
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

    if ssh {
        let mut keys = Vec::new();
        for key in &local_secrets {
            if !keys.iter().any(|existing| existing == key) {
                keys.push(key.clone());
            }
        }
        let options = SandboxSshOptions::default().with_secret_keys(keys.clone());
        let info = client
            .sandboxes()
            .start_ssh_tunnel(&sandbox, options)
            .await?;
        eprintln!("Host: {}", info.host);
        eprintln!("Port: {}", info.port);
        if keys.is_empty() {
            eprintln!(
                "Command: ssh -o StrictHostKeyChecking=accept-new root@{} -p {}",
                info.host, info.port
            );
        } else {
            eprintln!(
                "Command: ssh -o StrictHostKeyChecking=accept-new -o SendEnv={} root@{} -p {}",
                keys.join(","),
                info.host,
                info.port
            );
        }
    }
    Ok(())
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
        if sandboxes.is_empty() {
            println!("No sandboxes found.");
            return Ok(());
        }
        for sandbox in sandboxes {
            let name = sandbox.name.as_deref().unwrap_or(&sandbox.id);
            println!("{}", name);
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
        println!("Terminated sandbox {}", sandbox_id);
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
    println!("Terminated sandbox {} in app {}", sandbox_name, app_name);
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
        if tunnels_map.is_empty() {
            println!("No tunnels found.");
            return Ok(());
        }

        // Simple table output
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
        println!("Sandbox exited successfully");
        return Ok(());
    }

    if result.exit_code != 0 {
        if let Some(exception) = result.exception {
            eprintln!("{}", exception);
        }
        eprintln!(
            "Sandbox exited with code {} ({})",
            result.exit_code, result.status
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
    secret_key: Vec<String>,
    timeout: u32,
    tunnel_timeout: f32,
    retries: u32,
) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let sandbox = client.sandboxes().from_id(sandbox_id).await?;

    let mut options = SandboxSshOptions::default()
        .with_timeout(timeout)
        .with_tunnel_timeout(tunnel_timeout)
        .with_retries(retries);
    let mut keys = Vec::new();
    for key in &secret_key {
        if !keys.iter().any(|existing| existing == key) {
            keys.push(key.clone());
        }
    }
    if !keys.is_empty() {
        options = options.with_secret_keys(keys.clone());
    }

    let info = client
        .sandboxes()
        .start_ssh_tunnel(&sandbox, options)
        .await?;
    println!("Host: {}", info.host);
    println!("Port: {}", info.port);
    if keys.is_empty() {
        println!(
            "Command: ssh -o StrictHostKeyChecking=accept-new root@{} -p {}",
            info.host, info.port
        );
    } else {
        println!(
            "Command: ssh -o StrictHostKeyChecking=accept-new -o SendEnv={} root@{} -p {}",
            keys.join(","),
            info.host,
            info.port
        );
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
