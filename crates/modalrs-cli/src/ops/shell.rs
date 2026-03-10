use std::collections::HashMap;
use std::fs;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use modal_rs::{
    App, AppOptions, Image, ModalClient, SandboxExecExitStatus, SandboxExecOptions,
    SandboxExecOutputStream, SandboxExecStream, SandboxListOptions, SandboxOptions, SandboxPtyInfo,
    SandboxResources, SandboxVolumeMount, Secret, SecretFromNameOptions, VolumeCreateOptions,
    VolumeDeleteOptions, VolumeFromNameOptions, VolumeFsVersion, VolumeUploadFile,
    VolumeUploadOptions,
};
use tokio::io::{AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::time::{self, Duration, MissedTickBehavior};
use uuid::Uuid;

const DEFAULT_SHELL_COMMAND: &str = "/bin/bash";
const DEFAULT_SHELL_APP_NAME: &str = "modalrs-shell";
const DEFAULT_DEBIAN_SLIM_IMAGE_TAG: &str = "debian:bookworm-slim";
const DEFAULT_LOCAL_MOUNT_PATH: &str = "/modal/local";
const DEFAULT_VOLUME_MOUNT_ROOT: &str = "/volumes";
const SANDBOX_ID_PREFIX: &str = "sb-";
const TASK_ID_PREFIX: &str = "ta-";
const IMAGE_ID_PREFIX: &str = "im-";
const DEFAULT_PTY_ROWS: u32 = 24;
const DEFAULT_PTY_COLS: u32 = 80;
const STDIN_READ_CHUNK_BYTES: usize = 4 * 1024;
const PTY_STDIN_BATCH_FLUSH_BYTES: usize = 1;
const PTY_STDIN_BATCH_FLUSH_INTERVAL: Duration = Duration::from_millis(1);
const NONPTY_STDIN_BATCH_FLUSH_BYTES: usize = 16 * 1024;
const NONPTY_STDIN_BATCH_FLUSH_INTERVAL: Duration = Duration::from_millis(8);

#[derive(Debug, Clone, Default)]
pub struct ShellLaunchOptions {
    pub app_name: Option<String>,
    pub sandbox_name: Option<String>,
    pub image_id: Option<String>,
    pub from: Option<String>,
    pub debian_slim: bool,
    pub apt_packages: Vec<String>,
    pub run_commands: Vec<String>,
    pub secret_names: Vec<String>,
    pub volume_mounts: Vec<String>,
    pub env: HashMap<String, String>,
    pub workdir: Option<String>,
    pub cpu_milli: Option<u32>,
    pub memory_mb: Option<u32>,
    pub gpu_type: Option<String>,
    pub cloud_provider: Option<String>,
    pub regions: Vec<String>,
    pub local_files: Vec<String>,
    pub local_mount_path: Option<String>,
}

impl ShellLaunchOptions {
    fn has_any_flags(&self) -> bool {
        self.app_name.is_some()
            || self.sandbox_name.is_some()
            || self.image_id.is_some()
            || self.from.is_some()
            || self.debian_slim
            || !self.apt_packages.is_empty()
            || !self.run_commands.is_empty()
            || !self.secret_names.is_empty()
            || !self.volume_mounts.is_empty()
            || !self.env.is_empty()
            || self.workdir.is_some()
            || self.cpu_milli.is_some()
            || self.memory_mb.is_some()
            || self.gpu_type.is_some()
            || self.cloud_provider.is_some()
            || !self.regions.is_empty()
            || !self.local_files.is_empty()
            || self.local_mount_path.is_some()
    }

    fn has_recipe_flags(&self) -> bool {
        self.from.is_some()
            || self.debian_slim
            || !self.apt_packages.is_empty()
            || !self.run_commands.is_empty()
    }
}

#[derive(Debug, Clone)]
pub struct ShellFlowRequest {
    pub reference: Option<String>,
    pub command: Vec<String>,
    pub cmd_provided: bool,
    pub pty: bool,
    pub task_wait_timeout_secs: f32,
    pub launch: ShellLaunchOptions,
}

#[derive(Debug, Clone)]
pub struct ShellRequest {
    pub sandbox_id: String,
    pub command: Vec<String>,
    pub cmd_provided: bool,
    pub pty: bool,
    pub task_wait_timeout_secs: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ShellMode {
    AttachSandbox(String),
    AttachTask(String),
    Launch(LaunchImageSource),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum LaunchImageSource {
    ExistingImage(String),
    Recipe(ShellImageRecipe),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ShellImageRecipe {
    base_tag: String,
    apt_packages: Vec<String>,
    run_commands: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedVolumeMount {
    volume_name: String,
    mount_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedLocalFile {
    source: PathBuf,
    target: String,
}

#[derive(Debug, Clone)]
struct LocalVolumePlan {
    name: String,
    mount_path: String,
    uploads: Vec<VolumeUploadFile>,
}

#[derive(Debug, Clone, Copy)]
struct StdinBatchConfig {
    flush_bytes: usize,
    flush_interval: Duration,
}

impl StdinBatchConfig {
    fn for_session(pty: bool) -> Self {
        if pty {
            return Self {
                flush_bytes: PTY_STDIN_BATCH_FLUSH_BYTES,
                flush_interval: PTY_STDIN_BATCH_FLUSH_INTERVAL,
            };
        }

        Self {
            flush_bytes: NONPTY_STDIN_BATCH_FLUSH_BYTES,
            flush_interval: NONPTY_STDIN_BATCH_FLUSH_INTERVAL,
        }
    }
}

pub async fn run_shell_flow(
    client: &mut ModalClient,
    environment: &str,
    request: ShellFlowRequest,
) -> Result<()> {
    let mode = classify_shell_mode(&request)?;
    match mode {
        ShellMode::AttachSandbox(sandbox_id) => {
            run_shell(
                client,
                ShellRequest {
                    sandbox_id,
                    command: request.command,
                    cmd_provided: request.cmd_provided,
                    pty: request.pty,
                    task_wait_timeout_secs: request.task_wait_timeout_secs,
                },
            )
            .await
        }
        ShellMode::AttachTask(task_id) => {
            let sandbox_id = resolve_sandbox_for_task(client, environment, &task_id).await?;
            run_shell(
                client,
                ShellRequest {
                    sandbox_id,
                    command: request.command,
                    cmd_provided: request.cmd_provided,
                    pty: request.pty,
                    task_wait_timeout_secs: request.task_wait_timeout_secs,
                },
            )
            .await
        }
        ShellMode::Launch(image_source) => {
            run_shell_launch(client, environment, request, image_source).await
        }
    }
}

fn classify_shell_mode(request: &ShellFlowRequest) -> Result<ShellMode> {
    let reference = normalize_non_empty(request.reference.as_deref()).map(ToOwned::to_owned);
    if let Some(reference) = reference.as_deref() {
        if reference.starts_with(SANDBOX_ID_PREFIX) {
            if request.launch.has_any_flags() {
                return Err(anyhow!(
                    "launch flags are not allowed when attaching to an existing sandbox (`sb-...`)"
                ));
            }
            return Ok(ShellMode::AttachSandbox(reference.to_string()));
        }
        if reference.starts_with(TASK_ID_PREFIX) {
            if request.launch.has_any_flags() {
                return Err(anyhow!(
                    "launch flags are not allowed when attaching to an existing task (`ta-...`)"
                ));
            }
            return Ok(ShellMode::AttachTask(reference.to_string()));
        }
    }

    if let Some(reference) = reference.as_deref()
        && looks_like_python_function_ref(reference)
    {
        return Err(anyhow!(
            "Python function references (for example `path.py::func`) are not supported in `modalrs shell`; use an image id (`im-...`) or launch flags instead"
        ));
    }

    let mut launch = request.launch.clone();
    if let Some(reference) = reference {
        if reference.starts_with(IMAGE_ID_PREFIX) {
            if let Some(explicit_image_id) = normalize_non_empty(launch.image_id.as_deref())
                && explicit_image_id != reference
            {
                return Err(anyhow!(
                    "conflicting image ids: positional reference `{}` does not match `--image-id {}`",
                    reference,
                    explicit_image_id
                ));
            }
            launch.image_id = Some(reference);
        } else if !launch.has_any_flags() {
            return Err(anyhow!(
                "unsupported shell reference `{}`; expected `sb-...`, `ta-...`, or `im-...`",
                reference
            ));
        } else {
            return Err(anyhow!(
                "unsupported shell reference `{}`; pass `sb-...`/`ta-...` for attach mode, or omit the positional ref in launch mode",
                reference
            ));
        }
    }

    let source = resolve_launch_image_source(&launch)?;
    Ok(ShellMode::Launch(source))
}

fn resolve_launch_image_source(launch: &ShellLaunchOptions) -> Result<LaunchImageSource> {
    if launch.debian_slim && normalize_non_empty(launch.from.as_deref()).is_some() {
        return Err(anyhow!(
            "`--debian-slim` and `--from` are mutually exclusive; provide one base image selector"
        ));
    }

    let image_id = normalize_non_empty(launch.image_id.as_deref()).map(ToOwned::to_owned);
    if image_id.is_some() && launch.has_recipe_flags() {
        return Err(anyhow!(
            "cannot combine existing image references (`im-...` / `--image-id`) with recipe flags (`--from`, `--debian-slim`, `--apt-install`, `--run-command`)"
        ));
    }

    if let Some(image_id) = image_id {
        return Ok(LaunchImageSource::ExistingImage(image_id));
    }

    let base_tag = if launch.debian_slim {
        DEFAULT_DEBIAN_SLIM_IMAGE_TAG.to_string()
    } else if let Some(from) = normalize_non_empty(launch.from.as_deref()) {
        from.to_string()
    } else {
        return Err(anyhow!(
            "launch mode requires an image source: pass `im-...`, `--image-id`, `--from`, or `--debian-slim`"
        ));
    };

    Ok(LaunchImageSource::Recipe(ShellImageRecipe {
        base_tag,
        apt_packages: normalize_csv_values(&launch.apt_packages),
        run_commands: normalize_values(&launch.run_commands),
    }))
}

async fn run_shell_launch(
    client: &mut ModalClient,
    environment: &str,
    request: ShellFlowRequest,
    image_source: LaunchImageSource,
) -> Result<()> {
    let app_name = launch_app_name(&request.launch);
    let app = client
        .apps()
        .from_name(&app_name, environment, AppOptions::create_if_missing())
        .await
        .with_context(|| format!("failed to resolve launch app `{app_name}`"))?;

    let image = resolve_launch_image(client, &app, image_source).await?;
    let (sandbox_options, local_volume_name) =
        build_launch_sandbox_options(client, environment, &request.launch).await?;
    let sandbox = match client.sandbox().create(&app, &image, sandbox_options).await {
        Ok(sandbox) => sandbox,
        Err(err) => {
            if let Some(local_volume_name) = local_volume_name.as_deref() {
                let _ = client
                    .volume()
                    .delete(
                        local_volume_name,
                        environment,
                        VolumeDeleteOptions::allow_missing(),
                    )
                    .await;
            }
            return Err(err).context("failed to create shell sandbox");
        }
    };
    let sandbox_id = sandbox.id().to_string();

    let shell_result = run_shell(
        client,
        ShellRequest {
            sandbox_id: sandbox_id.clone(),
            command: request.command,
            cmd_provided: request.cmd_provided,
            pty: request.pty,
            task_wait_timeout_secs: request.task_wait_timeout_secs,
        },
    )
    .await;

    let cleanup_result = cleanup_launch_resources(
        client,
        environment,
        &sandbox_id,
        local_volume_name.as_deref(),
    )
    .await;

    match (shell_result, cleanup_result) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(shell_err), Ok(())) => Err(shell_err),
        (Ok(()), Err(cleanup_err)) => Err(cleanup_err),
        (Err(shell_err), Err(cleanup_err)) => {
            Err(shell_err.context(format!("shell launch cleanup also failed: {cleanup_err:#}")))
        }
    }
}

async fn resolve_launch_image(
    client: &mut ModalClient,
    app: &App,
    source: LaunchImageSource,
) -> Result<Image> {
    match source {
        LaunchImageSource::ExistingImage(image_id) => Ok(Image::from_id(image_id)),
        LaunchImageSource::Recipe(recipe) => {
            let mut image = Image::from_registry(recipe.base_tag);
            if !recipe.apt_packages.is_empty() {
                image = image.apt_install(recipe.apt_packages)?;
            }
            if !recipe.run_commands.is_empty() {
                image = image.run_commands(recipe.run_commands)?;
            }
            image
                .build(client, app)
                .await
                .context("failed to build shell launch image")?;
            Ok(image)
        }
    }
}

async fn build_launch_sandbox_options(
    client: &mut ModalClient,
    environment: &str,
    launch: &ShellLaunchOptions,
) -> Result<(SandboxOptions, Option<String>)> {
    let mut options = SandboxOptions::default();
    if let Some(name) = normalize_non_empty(launch.sandbox_name.as_deref()) {
        options = options.with_name(name);
    }
    if let Some(workdir) = normalize_non_empty(launch.workdir.as_deref()) {
        options = options.with_workdir(workdir);
    }
    if !launch.env.is_empty() {
        options = options.with_env(launch.env.clone());
    }

    let secret_names = normalize_values(&launch.secret_names);
    if !secret_names.is_empty() {
        options = options.with_secrets(resolve_secrets(client, environment, &secret_names).await?);
    }

    let mut mounts = resolve_volume_mounts(client, environment, &launch.volume_mounts).await?;
    let local_volume_plan = plan_local_volume(launch)?;
    if let Some(plan) = local_volume_plan.as_ref() {
        let volume = client
            .volume()
            .create(
                &plan.name,
                environment,
                VolumeCreateOptions::default().with_version(VolumeFsVersion::V2),
            )
            .await
            .with_context(|| format!("failed to create local payload volume `{}`", plan.name))?;
        let upload_result = client
            .volume()
            .upload(
                &volume,
                plan.uploads.clone(),
                VolumeUploadOptions::default().with_overwrite(true),
            )
            .await;
        if let Err(err) = upload_result {
            let _ = client
                .volume()
                .delete(
                    &plan.name,
                    environment,
                    VolumeDeleteOptions::allow_missing(),
                )
                .await;
            return Err(err).with_context(|| {
                format!("failed to upload local shell files into `{}`", plan.name)
            });
        }
        mounts.push(SandboxVolumeMount::new(
            volume.id(),
            plan.mount_path.clone(),
        ));
    }
    if !mounts.is_empty() {
        options = options.with_volumes(mounts);
    }

    if let Some(resources) = build_sandbox_resources(launch) {
        options = options.with_resources(resources);
    }
    if let Some(cloud_provider) = normalize_non_empty(launch.cloud_provider.as_deref()) {
        options = options.with_cloud_provider(cloud_provider);
    }
    let regions = normalize_values(&launch.regions);
    if !regions.is_empty() {
        options = options.with_regions(regions);
    }

    Ok((options, local_volume_plan.map(|plan| plan.name)))
}

fn build_sandbox_resources(launch: &ShellLaunchOptions) -> Option<SandboxResources> {
    let mut resources = SandboxResources::default();
    let mut has_resources = false;
    if let Some(memory_mb) = launch.memory_mb.filter(|value| *value > 0) {
        resources = resources.with_memory_mb(memory_mb);
        has_resources = true;
    }
    if let Some(cpu_milli) = launch.cpu_milli.filter(|value| *value > 0) {
        resources = resources.with_milli_cpu(cpu_milli);
        has_resources = true;
    }
    if let Some(gpu_type) = normalize_non_empty(launch.gpu_type.as_deref()) {
        resources = resources.with_gpu_type(gpu_type.to_string());
        has_resources = true;
    }
    has_resources.then_some(resources)
}

async fn resolve_sandbox_for_task(
    client: &mut ModalClient,
    environment: &str,
    task_id: &str,
) -> Result<String> {
    let list_options = SandboxListOptions {
        app_id: None,
        environment_name: Some(environment.to_string()),
        include_finished: false,
        before_timestamp: None,
        tags: Vec::new(),
    };
    let sandboxes = client.sandbox().list(list_options).await?;
    if let Some(sandbox) = sandboxes
        .iter()
        .find(|sandbox| sandbox.task_info.as_ref().map(|task| task.id.as_str()) == Some(task_id))
    {
        return Ok(sandbox.id.clone());
    }

    let finished = client
        .sandbox()
        .list(SandboxListOptions {
            app_id: None,
            environment_name: Some(environment.to_string()),
            include_finished: true,
            before_timestamp: None,
            tags: Vec::new(),
        })
        .await?;
    if finished
        .iter()
        .any(|sandbox| sandbox.task_info.as_ref().map(|task| task.id.as_str()) == Some(task_id))
    {
        return Err(anyhow!(
            "task `{task_id}` exists but is not attached to a running sandbox"
        ));
    }

    Err(anyhow!(
        "could not resolve a running sandbox for task `{task_id}` in environment `{environment}`"
    ))
}

async fn resolve_secrets(
    client: &mut ModalClient,
    environment: &str,
    names: &[String],
) -> Result<Vec<Secret>> {
    let mut secrets = Vec::with_capacity(names.len());
    for name in names {
        let secret = client
            .secret()
            .from_name(name, environment, SecretFromNameOptions::default())
            .await
            .with_context(|| format!("failed to resolve secret `{name}`"))?;
        secrets.push(secret);
    }
    Ok(secrets)
}

async fn resolve_volume_mounts(
    client: &mut ModalClient,
    environment: &str,
    specs: &[String],
) -> Result<Vec<SandboxVolumeMount>> {
    let mut mounts = Vec::new();
    for spec in specs {
        let parsed = parse_volume_mount(spec)?;
        let volume = client
            .volume()
            .from_name(
                &parsed.volume_name,
                environment,
                VolumeFromNameOptions::default(),
            )
            .await
            .with_context(|| format!("failed to resolve volume `{}`", parsed.volume_name))?;
        mounts.push(
            SandboxVolumeMount::new(volume.id(), parsed.mount_path)
                .with_read_only(volume.is_read_only()),
        );
    }
    Ok(mounts)
}

fn parse_volume_mount(raw: &str) -> Result<ParsedVolumeMount> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(anyhow!("volume mounts cannot be empty"));
    }

    let (name_part, mount_part) = match trimmed.split_once(':') {
        Some((name, mount)) => (name.trim(), Some(mount.trim())),
        None => (trimmed, None),
    };
    if name_part.is_empty() {
        return Err(anyhow!("volume mount is missing a volume name"));
    }

    let mount_path = match mount_part {
        Some("") => {
            return Err(anyhow!(
                "volume mount `{}` has an empty container mount path",
                raw
            ));
        }
        Some(path) => normalize_mount_path(path),
        None => normalize_mount_path(&format!("{DEFAULT_VOLUME_MOUNT_ROOT}/{name_part}")),
    };

    Ok(ParsedVolumeMount {
        volume_name: name_part.to_string(),
        mount_path,
    })
}

fn plan_local_volume(launch: &ShellLaunchOptions) -> Result<Option<LocalVolumePlan>> {
    if launch.local_files.is_empty() {
        return Ok(None);
    }

    let specs = launch
        .local_files
        .iter()
        .map(|value| parse_local_file(value))
        .collect::<Result<Vec<_>>>()?;
    let uploads = build_local_uploads(&specs)?;
    if uploads.is_empty() {
        return Err(anyhow!(
            "no files were discovered from `--add-local` inputs; pass at least one file or non-empty directory"
        ));
    }

    Ok(Some(LocalVolumePlan {
        name: format!("modalrs-shell-local-{}", Uuid::new_v4().simple()),
        mount_path: normalize_mount_path(
            normalize_non_empty(launch.local_mount_path.as_deref())
                .unwrap_or(DEFAULT_LOCAL_MOUNT_PATH),
        ),
        uploads,
    }))
}

fn parse_local_file(raw: &str) -> Result<ParsedLocalFile> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(anyhow!("local file specs cannot be empty"));
    }

    let as_path = PathBuf::from(trimmed);
    let (source_part, target_part) = if as_path.exists() {
        (trimmed, None)
    } else if let Some((source, target)) = trimmed.split_once(':') {
        (source.trim(), Some(target.trim()))
    } else {
        (trimmed, None)
    };

    if source_part.is_empty() {
        return Err(anyhow!("`--add-local` is missing a local source path"));
    }
    let source = PathBuf::from(source_part);
    if !source.exists() {
        return Err(anyhow!(
            "local source `{}` does not exist",
            source.display()
        ));
    }
    if !source.is_file() && !source.is_dir() {
        return Err(anyhow!(
            "local source `{}` must be a file or directory",
            source.display()
        ));
    }

    let target = if let Some(target) = target_part {
        if target.is_empty() {
            return Err(anyhow!(
                "`--add-local {}` has an empty target path after ':'",
                raw
            ));
        }
        normalize_remote_target(target)
    } else {
        default_remote_target(&source)?
    };

    Ok(ParsedLocalFile { source, target })
}

fn default_remote_target(source: &Path) -> Result<String> {
    let name = source
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| {
            anyhow!(
                "cannot derive default remote target for local source `{}`",
                source.display()
            )
        })?;
    Ok(normalize_remote_target(name))
}

fn build_local_uploads(specs: &[ParsedLocalFile]) -> Result<Vec<VolumeUploadFile>> {
    let mut uploads = Vec::new();
    for spec in specs {
        if spec.source.is_file() {
            let bytes = fs::read(&spec.source)
                .with_context(|| format!("failed to read {}", spec.source.display()))?;
            let target = remote_target_for_file(&spec.source, &spec.target);
            uploads.push(VolumeUploadFile::new(target, bytes));
            continue;
        }

        for file in walk_files(&spec.source)? {
            let bytes =
                fs::read(&file).with_context(|| format!("failed to read {}", file.display()))?;
            let relative = file
                .strip_prefix(&spec.source)
                .with_context(|| format!("failed to relativize {}", file.display()))?;
            let target = join_remote(&spec.target, &relative.to_string_lossy().replace('\\', "/"));
            uploads.push(VolumeUploadFile::new(target, bytes));
        }
    }
    Ok(uploads)
}

fn walk_files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        for entry in
            fs::read_dir(&path).with_context(|| format!("failed to read {}", path.display()))?
        {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.is_file() {
                files.push(path);
            }
        }
    }
    Ok(files)
}

fn remote_target_for_file(local_path: &Path, remote_path: &str) -> String {
    if remote_path.ends_with('/') || remote_path == "/" {
        let name = local_path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("upload.bin");
        join_remote(remote_path, name)
    } else {
        remote_path.to_string()
    }
}

fn join_remote(base: &str, suffix: &str) -> String {
    let base = if base.is_empty() { "/" } else { base };
    let base = base.trim_end_matches('/');
    if suffix.is_empty() {
        return if base.is_empty() {
            "/".to_string()
        } else {
            base.to_string()
        };
    }
    if base.is_empty() {
        format!("/{}", suffix.trim_start_matches('/'))
    } else {
        format!("{}/{}", base, suffix.trim_start_matches('/'))
    }
}

async fn cleanup_launch_resources(
    client: &mut ModalClient,
    environment: &str,
    sandbox_id: &str,
    local_volume_name: Option<&str>,
) -> Result<()> {
    if let Ok(sandbox) = client.sandbox().from_id(sandbox_id).await {
        let _ = sandbox.terminate(client).await;
    }
    if let Some(local_volume_name) = local_volume_name {
        client
            .volume()
            .delete(
                local_volume_name,
                environment,
                VolumeDeleteOptions::allow_missing(),
            )
            .await
            .with_context(|| {
                format!("failed to delete local payload volume `{local_volume_name}`")
            })?;
    }
    Ok(())
}

fn normalize_values(values: &[String]) -> Vec<String> {
    let mut normalized = Vec::new();
    for value in values {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !normalized
            .iter()
            .any(|existing: &String| existing == trimmed)
        {
            normalized.push(trimmed.to_string());
        }
    }
    normalized
}

fn normalize_csv_values(values: &[String]) -> Vec<String> {
    let mut normalized = Vec::new();
    for value in values {
        for part in value.split(',') {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                continue;
            }
            if !normalized
                .iter()
                .any(|existing: &String| existing == trimmed)
            {
                normalized.push(trimmed.to_string());
            }
        }
    }
    normalized
}

fn normalize_non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|trimmed| !trimmed.is_empty())
}

fn normalize_mount_path(path: &str) -> String {
    let trimmed = path.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return "/".to_string();
    }
    if trimmed.starts_with('/') {
        trimmed.to_string()
    } else {
        format!("/{trimmed}")
    }
}

fn normalize_remote_target(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return "/".to_string();
    }
    if trimmed.starts_with('/') {
        trimmed.to_string()
    } else {
        format!("/{trimmed}")
    }
}

fn looks_like_python_function_ref(reference: &str) -> bool {
    reference.contains("::")
        || reference.ends_with(".py")
        || reference.contains(".py:")
        || reference.starts_with("module:")
}

fn launch_app_name(launch: &ShellLaunchOptions) -> String {
    normalize_non_empty(launch.app_name.as_deref())
        .unwrap_or(DEFAULT_SHELL_APP_NAME)
        .to_string()
}

pub fn parse_shell_command(cmd: Option<&str>) -> Result<(Vec<String>, bool)> {
    let Some(raw) = cmd else {
        return Ok((vec![DEFAULT_SHELL_COMMAND.to_string()], false));
    };

    let parsed =
        shlex::split(raw).ok_or_else(|| anyhow!("failed to parse `--cmd`; check shell quoting"))?;
    if parsed.is_empty() {
        return Err(anyhow!("`--cmd` cannot resolve to an empty command"));
    }

    Ok((parsed, true))
}

pub async fn run_shell(client: &mut ModalClient, request: ShellRequest) -> Result<()> {
    let mut exec_options = SandboxExecOptions::new(request.command)
        .with_task_wait_timeout(request.task_wait_timeout_secs);
    if request.pty {
        exec_options = exec_options.with_pty_info(build_shell_pty_info());
    }

    run_exec_stream(
        client,
        &request.sandbox_id,
        exec_options,
        request.cmd_provided,
    )
    .await
}

pub async fn run_exec_stream(
    client: &mut ModalClient,
    sandbox_id: &str,
    exec_options: SandboxExecOptions,
    cmd_provided: bool,
) -> Result<()> {
    let sandbox = client.sandbox().from_id(sandbox_id).await?;
    let flush_output_each_chunk = exec_options.pty_info.is_some();

    let mut exec_stream = sandbox
        .exec_stream(client, exec_options)
        .await
        .with_context(|| format!("failed to start shell exec in sandbox '{sandbox_id}'"))?;

    let stdout_stream = exec_stream
        .take_stdout()
        .context("shell exec did not expose stdout stream")?;
    let stderr_stream = exec_stream
        .take_stderr()
        .context("shell exec did not expose stderr stream")?;
    let wait_handle = exec_stream
        .take_wait()
        .context("shell exec did not expose wait handle")?;

    let stdout_task = tokio::spawn(forward_stdout(stdout_stream, flush_output_each_chunk));
    let stderr_task = tokio::spawn(forward_stderr(stderr_stream, flush_output_each_chunk));

    let stdin_task = if cmd_provided {
        exec_stream.close_stdin().await?;
        None
    } else {
        let use_raw_terminal = flush_output_each_chunk && io::stdin().is_terminal();
        let stdin_batch_config = StdinBatchConfig::for_session(flush_output_each_chunk);
        Some(tokio::spawn(pipe_stdin_batched(
            exec_stream,
            use_raw_terminal,
            stdin_batch_config,
        )))
    };

    let exit_status = wait_handle
        .await
        .context("failed to join shell wait task")??;

    if let Some(stdin_task) = stdin_task {
        stdin_task.abort();
        match stdin_task.await {
            Ok(Ok(())) => {}
            Ok(Err(err)) => return Err(err).context("stdin forwarding failed"),
            Err(join_err) if join_err.is_cancelled() => {}
            Err(join_err) => return Err(join_err).context("stdin task failed"),
        }
    }

    stdout_task
        .await
        .context("stdout task failed to join")?
        .context("stdout forwarding failed")?;
    stderr_task
        .await
        .context("stderr task failed to join")?
        .context("stderr forwarding failed")?;

    ensure_successful_exit(exit_status)
}

fn ensure_successful_exit(exit_status: SandboxExecExitStatus) -> Result<()> {
    match exit_status {
        SandboxExecExitStatus::Code(0) => Ok(()),
        SandboxExecExitStatus::Code(code) => {
            Err(anyhow!("shell command exited with status {code}"))
        }
        SandboxExecExitStatus::Signal(signal) => {
            Err(anyhow!("shell command terminated by signal {signal}"))
        }
    }
}

async fn pipe_stdin_batched(
    mut exec_stream: SandboxExecStream,
    use_raw_terminal: bool,
    batch_config: StdinBatchConfig,
) -> Result<()> {
    let _raw_terminal = RawTerminalGuard::maybe_enable(use_raw_terminal)?;
    let mut stdin = tokio::io::stdin();
    let mut read_buf = vec![0u8; STDIN_READ_CHUNK_BYTES];
    let mut pending = Vec::with_capacity(batch_config.flush_bytes.max(1024));

    let mut flush_tick = time::interval(batch_config.flush_interval);
    flush_tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    flush_tick.tick().await;

    loop {
        tokio::select! {
            read_result = stdin.read(&mut read_buf) => {
                let bytes_read = read_result?;
                if bytes_read == 0 {
                    flush_pending_input(&mut exec_stream, &mut pending).await?;
                    exec_stream.close_stdin().await?;
                    break;
                }

                pending.extend_from_slice(&read_buf[..bytes_read]);
                if pending.len() >= batch_config.flush_bytes {
                    flush_pending_input(&mut exec_stream, &mut pending).await?;
                }
            }
            _ = flush_tick.tick(), if !pending.is_empty() => {
                flush_pending_input(&mut exec_stream, &mut pending).await?;
            }
        }
    }

    Ok(())
}

async fn flush_pending_input(
    exec_stream: &mut SandboxExecStream,
    pending: &mut Vec<u8>,
) -> Result<()> {
    if pending.is_empty() {
        return Ok(());
    }

    exec_stream.write_stdin(pending).await?;
    pending.clear();
    Ok(())
}

async fn forward_stdout(mut stream: SandboxExecOutputStream, flush_each_chunk: bool) -> Result<()> {
    let mut stdout = tokio::io::stdout();
    forward_output(&mut stream, &mut stdout, flush_each_chunk).await
}

async fn forward_stderr(mut stream: SandboxExecOutputStream, flush_each_chunk: bool) -> Result<()> {
    let mut stderr = tokio::io::stderr();
    forward_output(&mut stream, &mut stderr, flush_each_chunk).await
}

async fn forward_output<W>(
    stream: &mut SandboxExecOutputStream,
    writer: &mut W,
    flush_each_chunk: bool,
) -> Result<()>
where
    W: AsyncWrite + Unpin,
{
    while let Some(chunk) = stream.recv().await {
        let chunk = chunk?;
        writer.write_all(&chunk).await?;
        if flush_each_chunk {
            writer.flush().await?;
        }
    }
    writer.flush().await?;
    Ok(())
}

fn build_shell_pty_info() -> SandboxPtyInfo {
    #[cfg(unix)]
    {
        let (rows, cols) = terminal_size().unwrap_or((DEFAULT_PTY_ROWS, DEFAULT_PTY_COLS));
        SandboxPtyInfo::shell(rows, cols)
    }
    #[cfg(not(unix))]
    {
        SandboxPtyInfo::shell(DEFAULT_PTY_ROWS, DEFAULT_PTY_COLS)
    }
}

#[cfg(unix)]
fn terminal_size() -> Option<(u32, u32)> {
    let mut winsize = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: ioctl only writes to winsize and uses stdin fd.
    let result = unsafe { libc::ioctl(libc::STDIN_FILENO, libc::TIOCGWINSZ, &mut winsize) };
    if result == 0 && winsize.ws_row > 0 && winsize.ws_col > 0 {
        Some((u32::from(winsize.ws_row), u32::from(winsize.ws_col)))
    } else {
        None
    }
}

#[cfg(not(unix))]
fn terminal_size() -> Option<(u32, u32)> {
    None
}

struct RawTerminalGuard {
    enabled: bool,
    #[cfg(unix)]
    original_termios: Option<libc::termios>,
}

impl RawTerminalGuard {
    fn maybe_enable(enable: bool) -> Result<Self> {
        if !enable {
            return Ok(Self {
                enabled: false,
                #[cfg(unix)]
                original_termios: None,
            });
        }

        #[cfg(unix)]
        {
            let mut termios = std::mem::MaybeUninit::<libc::termios>::uninit();
            // SAFETY: tcgetattr writes into termios for stdin.
            let get_result = unsafe { libc::tcgetattr(libc::STDIN_FILENO, termios.as_mut_ptr()) };
            if get_result != 0 {
                return Err(anyhow!("failed to read terminal settings"));
            }

            // SAFETY: tcgetattr initialized termios on success above.
            let original_termios = unsafe { termios.assume_init() };
            let mut raw = original_termios;
            // SAFETY: cfmakeraw only mutates the provided termios.
            unsafe { libc::cfmakeraw(&mut raw) };
            // SAFETY: tcsetattr updates stdin terminal settings.
            let set_result =
                unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &raw as *const _) };
            if set_result != 0 {
                return Err(anyhow!("failed to enable raw terminal mode"));
            }

            Ok(Self {
                enabled: true,
                original_termios: Some(original_termios),
            })
        }

        #[cfg(not(unix))]
        {
            Err(anyhow!(
                "raw-terminal PTY input forwarding is only supported on Unix"
            ))
        }
    }
}

impl Drop for RawTerminalGuard {
    fn drop(&mut self) {
        if !self.enabled {
            return;
        }

        #[cfg(unix)]
        if let Some(original) = self.original_termios.take() {
            // SAFETY: restoring previously captured settings for stdin.
            unsafe {
                libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &original as *const _);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        LaunchImageSource, ShellFlowRequest, ShellLaunchOptions, ShellMode, classify_shell_mode,
        parse_local_file, parse_shell_command, parse_volume_mount,
    };
    use std::collections::HashMap;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn base_request(reference: Option<&str>) -> ShellFlowRequest {
        ShellFlowRequest {
            reference: reference.map(ToOwned::to_owned),
            command: vec!["echo".to_string(), "hello".to_string()],
            cmd_provided: true,
            pty: false,
            task_wait_timeout_secs: 5.0,
            launch: ShellLaunchOptions::default(),
        }
    }

    #[test]
    fn parse_shell_command_defaults_to_bash() {
        let (command, provided) = parse_shell_command(None).expect("default shell command");
        assert_eq!(command, vec!["/bin/bash".to_string()]);
        assert!(!provided);
    }

    #[test]
    fn classify_shell_mode_attaches_sandbox() {
        let request = base_request(Some("sb-123"));
        let mode = classify_shell_mode(&request).expect("attach mode");
        assert!(matches!(mode, ShellMode::AttachSandbox(id) if id == "sb-123"));
    }

    #[test]
    fn classify_shell_mode_rejects_launch_flags_for_attach() {
        let mut request = base_request(Some("sb-123"));
        request.launch = ShellLaunchOptions {
            image_id: Some("im-123".to_string()),
            ..Default::default()
        };
        let err =
            classify_shell_mode(&request).expect_err("attach mode should reject launch flags");
        assert!(
            err.to_string()
                .contains("launch flags are not allowed when attaching")
        );
    }

    #[test]
    fn classify_shell_mode_launches_from_image_ref() {
        let request = base_request(Some("im-123"));
        let mode = classify_shell_mode(&request).expect("launch mode");
        assert!(matches!(
            mode,
            ShellMode::Launch(LaunchImageSource::ExistingImage(id)) if id == "im-123"
        ));
    }

    #[test]
    fn classify_shell_mode_launches_from_recipe() {
        let mut request = base_request(None);
        request.launch = ShellLaunchOptions {
            from: Some("ubuntu:22.04".to_string()),
            apt_packages: vec!["git,curl".to_string()],
            run_commands: vec!["echo hi".to_string()],
            ..Default::default()
        };
        let mode = classify_shell_mode(&request).expect("recipe launch");
        assert!(matches!(
            mode,
            ShellMode::Launch(LaunchImageSource::Recipe(_))
        ));
    }

    #[test]
    fn classify_shell_mode_rejects_python_function_refs() {
        let request = base_request(Some("app.py::func"));
        let err = classify_shell_mode(&request).expect_err("python refs should be rejected");
        assert!(err.to_string().contains("not supported"));
    }

    #[test]
    fn parse_volume_mount_defaults_mount_path() {
        let parsed = parse_volume_mount("shared-data").expect("volume spec");
        assert_eq!(parsed.volume_name, "shared-data");
        assert_eq!(parsed.mount_path, "/volumes/shared-data");
    }

    #[test]
    fn parse_volume_mount_honors_explicit_mount_path() {
        let parsed = parse_volume_mount("shared:/data").expect("volume spec");
        assert_eq!(parsed.volume_name, "shared");
        assert_eq!(parsed.mount_path, "/data");
    }

    #[test]
    fn parse_local_file_defaults_target_name() {
        let mut path = std::env::temp_dir();
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        path.push(format!("modalrs_shell_{suffix}.txt"));
        fs::write(&path, "hello").expect("write temp file");

        let parsed = parse_local_file(path.to_str().expect("utf-8 path")).expect("local spec");
        assert_eq!(
            parsed.target,
            format!(
                "/{}",
                path.file_name()
                    .and_then(|value| value.to_str())
                    .unwrap_or("file")
            )
        );

        fs::remove_file(path).ok();
    }

    #[test]
    fn launch_flags_are_detected() {
        let options = ShellLaunchOptions {
            env: HashMap::from([(String::from("A"), String::from("1"))]),
            ..Default::default()
        };
        assert!(options.has_any_flags());
    }
}
