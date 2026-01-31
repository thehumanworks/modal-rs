use std::path::Path;

use anyhow::{bail, Context, Result};
use clap::{Args, Subcommand};
use modal_rs::{
    AppOptions, ModalClient, SandboxExecOptions, SandboxOptions, SandboxVolumeMount,
    VolumeFromNameOptions, VolumeFsVersion, VolumeUploadFile, VolumeUploadOptions,
};
use walkdir::WalkDir;

use crate::commands::env_name;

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
        name: String,
        #[arg(long, help = "Volume name to mount")]
        volume: Option<String>,
        #[arg(long, help = "App name", default_value = "msh")]
        app: String,
        #[arg(long, help = "Image ID")]
        image: Option<String>,
        #[arg(long, default_value = "/workdir", help = "Working directory / mount path")]
        workdir: String,
        #[arg(long, help = "Timeout in seconds", default_value = "300")]
        timeout: u32,
        #[arg(long, help = "Upload current directory to volume")]
        upload_cwd: bool,
        #[arg(long, default_value = "8", help = "Parallel upload concurrency")]
        put_concurrency: usize,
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
        sandbox_id: String,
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
}

pub async fn run(args: SandboxArgs, env: Option<String>) -> Result<()> {
    match args.command {
        SandboxCommands::Create {
            name,
            volume,
            app,
            image,
            workdir,
            timeout,
            upload_cwd,
            put_concurrency,
        } => {
            create(CreateParams {
                env,
                name,
                volume_name: volume,
                app_name: app,
                image_id: image,
                workdir,
                timeout,
                upload_cwd,
                put_concurrency,
            })
            .await
        }
        SandboxCommands::List { .. } => {
            bail!("sandbox list: not yet implemented (SDK missing SandboxService::list)")
        }
        SandboxCommands::Terminate { sandbox_id } => terminate(env, &sandbox_id).await,
        SandboxCommands::Exec {
            sandbox_id,
            command,
            pty,
        } => exec(&sandbox_id, command, pty).await,
        SandboxCommands::Logs { .. } => {
            bail!("sandbox logs: not yet implemented (SDK missing log streaming)")
        }
        SandboxCommands::Wait { .. } => {
            bail!("sandbox wait: not yet implemented (SDK missing wait with exit code)")
        }
    }
}

const DEFAULT_IMAGE_ID: &str = "im-WvQtea3MvL6X7KP65Rtv3n";

struct CreateParams {
    env: Option<String>,
    name: String,
    volume_name: Option<String>,
    app_name: String,
    image_id: Option<String>,
    workdir: String,
    timeout: u32,
    upload_cwd: bool,
    put_concurrency: usize,
}

async fn create(params: CreateParams) -> Result<()> {
    let CreateParams {
        env,
        name,
        volume_name,
        app_name,
        image_id,
        workdir,
        timeout,
        upload_cwd,
        put_concurrency,
    } = params;
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&client, env)?;

    let app = client
        .app()
        .from_name(&app_name, &environment, AppOptions::create_if_missing())
        .await?;

    let image_id_str = image_id.as_deref().unwrap_or(DEFAULT_IMAGE_ID);
    let image = client.image().from_id(image_id_str).await?;

    let mut sandbox_options = SandboxOptions::default()
        .with_name(name)
        .with_workdir(&workdir)
        .with_timeout(timeout);

    if let Some(vol_name) = volume_name {
        let volume = client
            .volumes()
            .from_name(
                &vol_name,
                &environment,
                VolumeFromNameOptions::create_if_missing().with_version(VolumeFsVersion::V2),
            )
            .await?;

        if upload_cwd {
            let cwd = std::env::current_dir().context("resolve current working directory")?;
            let files = collect_upload_files(&cwd)?;
            client
                .volumes()
                .upload(
                    &volume,
                    files,
                    VolumeUploadOptions::overwrite().with_put_concurrency(put_concurrency),
                )
                .await?;
            eprintln!("Uploaded current directory to volume '{}'", vol_name);
        }

        sandbox_options = sandbox_options
            .with_volumes(vec![SandboxVolumeMount::new(volume.id(), workdir)]);
    }

    let sandbox = client
        .sandboxes()
        .create(&app, &image, sandbox_options)
        .await?;

    println!("{}", sandbox.id());
    Ok(())
}

fn collect_upload_files(root: &Path) -> Result<Vec<VolumeUploadFile>> {
    let mut files = Vec::new();

    for entry in WalkDir::new(root).follow_links(false).into_iter().filter_entry(|e| {
        let name = e.file_name().to_string_lossy();
        name != ".git" && name != "target" && name != "node_modules"
    }) {
        let entry = entry.context("walk directory")?;
        if entry.file_type().is_dir() {
            continue;
        }
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .with_context(|| format!("path {} is not under {}", path.display(), root.display()))?;

        let data = std::fs::read(path)
            .with_context(|| format!("read file {}", path.display()))?;
        files.push(VolumeUploadFile::new(rel.to_string_lossy().to_string(), data));
    }

    if files.is_empty() {
        bail!("No files found to upload in {}", root.display());
    }

    Ok(files)
}

async fn terminate(_env: Option<String>, sandbox_id: &str) -> Result<()> {
    let mut client = ModalClient::connect().await?;
    let sandbox = client.sandboxes().from_id(sandbox_id).await?;
    client.sandboxes().terminate(&sandbox).await?;
    println!("Terminated sandbox {}", sandbox_id);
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
