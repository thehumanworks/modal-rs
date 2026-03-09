//! Modal Image abstraction.
//!
//! Images represent container environments for running Modal functions and sandboxes.

use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::api::generic_result::GenericStatus;
use crate::api::{
    BaseImage, GpuConfig, Image as ImageProto, ImageContextFile, ImageDeleteRequest,
    ImageFromIdRequest, ImageGetOrCreateRequest, ImageJoinStreamingRequest, ImageRegistryConfig,
    RegistryAuthType,
};
use crate::app::App;
use crate::client::ModalClient;
use crate::error::{Error, Result};
use crate::output::{OutputLogEntry, output_enabled, write_output};
use crate::secret::{Secret, merge_env_into_secrets};
use sha2::{Digest, Sha256};

/// Default tag used by [`Image::debian_slim`].
pub const DEFAULT_DEBIAN_SLIM_TAG: &str = "debian:bookworm-slim";

/// Registry authentication settings for [`Image::from_registry_with_options`].
#[derive(Debug, Clone)]
pub enum ImageRegistryAuth {
    /// Use static registry credentials stored in a Modal Secret.
    StaticCredentials { secret_id: String },
    /// Use AWS ECR credentials stored in a Modal Secret.
    Aws { secret_id: String },
    /// Use GCP Artifact Registry credentials stored in a Modal Secret.
    Gcp { secret_id: String },
}

impl ImageRegistryAuth {
    /// Construct static registry credentials from a Modal secret handle.
    pub fn static_credentials(secret: &Secret) -> Self {
        Self::StaticCredentials {
            secret_id: secret.id().to_string(),
        }
    }

    /// Construct AWS ECR credentials from a Modal secret handle.
    pub fn aws(secret: &Secret) -> Self {
        Self::Aws {
            secret_id: secret.id().to_string(),
        }
    }

    /// Construct GCP Artifact Registry credentials from a Modal secret handle.
    pub fn gcp(secret: &Secret) -> Self {
        Self::Gcp {
            secret_id: secret.id().to_string(),
        }
    }
}

/// Options for [`Image::from_registry_with_options`].
#[derive(Debug, Clone, Default)]
pub struct ImageFromRegistryOptions {
    /// Optional registry authentication configuration.
    pub registry_auth: Option<ImageRegistryAuth>,
    /// Optional Python version to bootstrap via `apt-get`.
    ///
    /// If omitted, installs the distro default `python3`, `python3-pip`, and `python3-venv`.
    pub add_python: Option<String>,
}

/// Represents a Modal container image.
///
/// Images can be referenced by ID (for existing images) or constructed
/// using builder methods for custom images.
///
/// # Examples
///
/// ```rust,no_run
/// use modal_rs::Image;
///
/// // Reference an existing image by ID
/// let image = Image::from_id("im-VLtrWlNmZ1eU0l2L2sKbHQ");
/// ```
///
/// ```rust,no_run
/// use modal_rs::Image;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let image = Image::from_registry("python:3.12-slim")
///     .apt_install(["git", "curl"])?
///     .env([("APP_ENV", "prod")])?
///     .workdir("/app")?
///     .run_commands([
///         "pip install -U pip",
///         "pip install -r requirements.txt",
///     ])?;
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone)]
pub struct Image {
    id: Option<String>,
    tag: Option<String>,
    base_image_id: Option<String>,
    layers: Vec<ImageLayer>,
    image_registry_config: Option<crate::api::ImageRegistryConfig>,
}

impl Image {
    /// Create an Image reference from an existing image ID.
    ///
    /// Use this when you have a pre-built image ID from the Modal dashboard
    /// or from a previous build.
    pub fn from_id(id: impl Into<String>) -> Self {
        Self {
            id: Some(id.into()),
            tag: None,
            base_image_id: None,
            layers: Vec::new(),
            image_registry_config: None,
        }
    }

    /// Create an Image from a public registry tag.
    pub fn from_registry(tag: impl Into<String>) -> Self {
        Self {
            id: None,
            tag: Some(tag.into()),
            base_image_id: None,
            layers: vec![ImageLayer::default()],
            image_registry_config: None,
        }
    }

    /// Create an Image from a Debian slim base tag.
    pub fn debian_slim() -> Self {
        Self::from_registry(DEFAULT_DEBIAN_SLIM_TAG)
    }

    /// Create an Image from a registry tag with optional auth and Python bootstrap settings.
    pub fn from_registry_with_options(
        tag: impl Into<String>,
        options: ImageFromRegistryOptions,
    ) -> Result<Self> {
        let mut image = Self {
            id: None,
            tag: Some(tag.into()),
            base_image_id: None,
            layers: vec![ImageLayer::default()],
            image_registry_config: options.registry_auth.map(image_registry_config_from_auth),
        };
        if let Some(version) = options.add_python {
            image = image.add_python(Some(version))?;
        }
        Ok(image)
    }

    /// Create an Image from a private registry using static credentials stored in a Secret.
    pub fn from_registry_with_static_credentials(tag: impl Into<String>, secret: &Secret) -> Self {
        Self::from_registry_with_auth(tag, secret.id().to_string(), RegistryAuthType::StaticCreds)
    }

    /// Create an Image from AWS ECR using credentials stored in a Secret.
    pub fn from_aws_ecr(tag: impl Into<String>, secret: &Secret) -> Self {
        Self::from_registry_with_auth(tag, secret.id().to_string(), RegistryAuthType::Aws)
    }

    /// Create an Image from GCP Artifact Registry using credentials stored in a Secret.
    pub fn from_gcp_artifact_registry(tag: impl Into<String>, secret: &Secret) -> Self {
        Self::from_registry_with_auth(tag, secret.id().to_string(), RegistryAuthType::Gcp)
    }

    /// Get the image ID.
    pub fn id(&self) -> Result<&str> {
        self.id
            .as_deref()
            .ok_or_else(|| Error::Invalid("image has not been built yet".to_string()))
    }

    /// Check if the image has been built.
    pub fn is_built(&self) -> bool {
        self.id.is_some()
    }

    /// Mark all layers to ignore Modal image cache for this build.
    pub fn with_force_build(&self) -> Self {
        let mut image = self.clone();
        if image.layers.is_empty() {
            image.layers.push(ImageLayer {
                force_build: true,
                ..Default::default()
            });
        } else {
            for layer in &mut image.layers {
                layer.force_build = true;
            }
        }
        if image.base_image_id.is_none()
            && image.tag.is_none()
            && let Some(existing_id) = image.id.take()
        {
            image.base_image_id = Some(existing_id);
        }
        image
    }

    fn from_registry_with_auth(
        tag: impl Into<String>,
        secret_id: String,
        registry_auth_type: RegistryAuthType,
    ) -> Self {
        Self {
            id: None,
            tag: Some(tag.into()),
            base_image_id: None,
            layers: vec![ImageLayer::default()],
            image_registry_config: Some(ImageRegistryConfig {
                registry_auth_type: registry_auth_type as i32,
                secret_id,
            }),
        }
    }

    /// Extend an image with a list of shell commands to run.
    pub fn run_commands<I, S>(&self, commands: I) -> Result<Self>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.run_commands_with(commands, ImageDockerfileCommandsOptions::default())
    }

    /// Extend an image with shell commands and per-layer build options.
    pub fn run_commands_with<I, S>(
        &self,
        commands: I,
        options: ImageDockerfileCommandsOptions,
    ) -> Result<Self>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let commands = commands.into_iter().map(Into::into).collect::<Vec<_>>();
        if commands.is_empty() {
            return Ok(self.clone());
        }

        let dockerfile_commands = commands
            .into_iter()
            .map(|command| format!("RUN {}", command))
            .collect();
        self.append_layer(dockerfile_commands, options)
    }

    /// Install Debian packages using `apt-get`.
    pub fn apt_install<I, S>(&self, packages: I) -> Result<Self>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.apt_install_with(packages, ImageDockerfileCommandsOptions::default())
    }

    /// Install Debian packages with per-layer build options.
    pub fn apt_install_with<I, S>(
        &self,
        packages: I,
        options: ImageDockerfileCommandsOptions,
    ) -> Result<Self>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let packages = packages.into_iter().map(Into::into).collect::<Vec<_>>();
        if packages.is_empty() {
            return Ok(self.clone());
        }

        let package_args = shell_join(&packages);
        let dockerfile_commands = vec![format!(
            "RUN apt-get update && apt-get install -y {} && rm -rf /var/lib/apt/lists/*",
            package_args
        )];
        self.append_layer(dockerfile_commands, options)
    }

    /// Bootstrap Python tooling into the image using `apt-get`.
    ///
    /// This helper is intentionally copy/build-context based and does not implement Python's
    /// deferred mount-layer semantics.
    pub fn add_python<V>(&self, version: Option<V>) -> Result<Self>
    where
        V: Into<String>,
    {
        self.add_python_with(version, ImageDockerfileCommandsOptions::default())
    }

    /// Bootstrap Python tooling into the image with per-layer build options.
    pub fn add_python_with<V>(
        &self,
        version: Option<V>,
        options: ImageDockerfileCommandsOptions,
    ) -> Result<Self>
    where
        V: Into<String>,
    {
        let version = version.map(Into::into);
        let command = python_bootstrap_command(version.as_deref())?;
        self.run_commands_with([command], options)
    }

    /// Install Python packages with `python3 -m pip install`.
    pub fn pip_install<I, S>(&self, packages: I) -> Result<Self>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.pip_install_with(packages, ImageDockerfileCommandsOptions::default())
    }

    /// Install Python packages with `python3 -m pip install` and per-layer build options.
    pub fn pip_install_with<I, S>(
        &self,
        packages: I,
        options: ImageDockerfileCommandsOptions,
    ) -> Result<Self>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let packages = packages.into_iter().map(Into::into).collect::<Vec<_>>();
        if packages.is_empty() {
            return Ok(self.clone());
        }

        let package_args = shell_join(&packages);
        let dockerfile_commands = vec![format!("RUN python3 -m pip install {}", package_args)];
        self.append_layer(dockerfile_commands, options)
    }

    /// Install Python packages from a local requirements file by copying it into the image build context.
    pub fn pip_install_from_requirements(&self, path: impl AsRef<Path>) -> Result<Self> {
        self.pip_install_from_requirements_with(path, ImageDockerfileCommandsOptions::default())
    }

    /// Install Python packages from a local requirements file with per-layer build options.
    pub fn pip_install_from_requirements_with(
        &self,
        path: impl AsRef<Path>,
        options: ImageDockerfileCommandsOptions,
    ) -> Result<Self> {
        let path = path.as_ref();
        let bytes = fs::read(path)
            .map_err(|err| Error::Invalid(format!("failed to read {}: {err}", path.display())))?;
        let context_file = build_context_file(path, &bytes, "requirements");
        let requirements_target = format!(
            "/tmp/modalrs-requirements-{}.txt",
            context_hash(path, &bytes)
        );
        let dockerfile_commands = vec![
            format_copy_command(&context_file.filename, &requirements_target),
            format!(
                "RUN python3 -m pip install -r {}",
                shell_quote(&requirements_target)
            ),
        ];
        self.append_layer_with_context(dockerfile_commands, vec![context_file], options)
    }

    /// Copy a local file into the built image.
    pub fn add_local_file(
        &self,
        local_path: impl AsRef<Path>,
        remote_path: impl Into<String>,
    ) -> Result<Self> {
        self.add_local_file_with(
            local_path,
            remote_path,
            ImageDockerfileCommandsOptions::default(),
        )
    }

    /// Copy a local file into the built image with per-layer build options.
    pub fn add_local_file_with(
        &self,
        local_path: impl AsRef<Path>,
        remote_path: impl Into<String>,
        options: ImageDockerfileCommandsOptions,
    ) -> Result<Self> {
        let local_path = local_path.as_ref();
        if !local_path.is_file() {
            return Err(Error::Invalid(format!(
                "local file {} does not exist or is not a file",
                local_path.display()
            )));
        }

        let bytes = fs::read(local_path).map_err(|err| {
            Error::Invalid(format!(
                "failed to read local file {}: {err}",
                local_path.display()
            ))
        })?;
        let context_file = build_context_file(local_path, &bytes, "file");
        let remote_target = normalize_file_copy_target(local_path, &remote_path.into())?;
        let dockerfile_commands = vec![format_copy_command(&context_file.filename, &remote_target)];
        self.append_layer_with_context(dockerfile_commands, vec![context_file], options)
    }

    /// Copy a local directory into the built image.
    pub fn add_local_dir(
        &self,
        local_dir: impl AsRef<Path>,
        remote_path: impl Into<String>,
    ) -> Result<Self> {
        self.add_local_dir_with(
            local_dir,
            remote_path,
            ImageDockerfileCommandsOptions::default(),
        )
    }

    /// Copy a local directory into the built image with per-layer build options.
    pub fn add_local_dir_with(
        &self,
        local_dir: impl AsRef<Path>,
        remote_path: impl Into<String>,
        options: ImageDockerfileCommandsOptions,
    ) -> Result<Self> {
        let local_dir = local_dir.as_ref();
        if !local_dir.is_dir() {
            return Err(Error::Invalid(format!(
                "local directory {} does not exist or is not a directory",
                local_dir.display()
            )));
        }

        let files = walk_local_files(local_dir)?;
        if files.is_empty() {
            return Err(Error::Invalid(format!(
                "local directory {} does not contain any files",
                local_dir.display()
            )));
        }

        let context_root = format!("modalrs-context/dir-{}", directory_context_hash(&files));
        let mut context_files = Vec::with_capacity(files.len());
        for path in files {
            let bytes = fs::read(&path).map_err(|err| {
                Error::Invalid(format!(
                    "failed to read local file {}: {err}",
                    path.display()
                ))
            })?;
            let relative_path = path.strip_prefix(local_dir).map_err(|err| {
                Error::Invalid(format!("failed to relativize {}: {err}", path.display()))
            })?;
            let relative = normalize_relative_context_path(relative_path)?;
            context_files.push(ImageContextFile {
                filename: format!("{context_root}/{relative}"),
                data: bytes,
            });
        }
        let target = ensure_trailing_slash(&normalize_container_path(&remote_path.into())?);
        let source = format!("{context_root}/");
        let dockerfile_commands = vec![format_copy_command(&source, &target)];
        self.append_layer_with_context(dockerfile_commands, context_files, options)
    }

    /// Set environment variables in the image.
    pub fn env<I, K, V>(&self, vars: I) -> Result<Self>
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        let vars = vars
            .into_iter()
            .map(|(key, value)| (key.into(), value.into()))
            .collect::<Vec<_>>();
        if vars.is_empty() {
            return Ok(self.clone());
        }

        let dockerfile_commands = vars
            .into_iter()
            .map(|(key, value)| format!("ENV {}={}", key, shell_quote(&value)))
            .collect();
        self.append_layer(
            dockerfile_commands,
            ImageDockerfileCommandsOptions::default(),
        )
    }

    /// Set the working directory for subsequent build steps.
    pub fn workdir(&self, path: impl Into<String>) -> Result<Self> {
        let path = path.into();
        let dockerfile_commands = vec![format!("WORKDIR {}", shell_quote(&path))];
        self.append_layer(
            dockerfile_commands,
            ImageDockerfileCommandsOptions::default(),
        )
    }

    /// Set the image entrypoint (Docker exec form).
    pub fn entrypoint<I, S>(&self, args: I) -> Result<Self>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let args = args.into_iter().map(Into::into).collect::<Vec<_>>();
        let dockerfile_commands = vec![format_exec_form("ENTRYPOINT", &args)];
        self.append_layer(
            dockerfile_commands,
            ImageDockerfileCommandsOptions::default(),
        )
    }

    /// Set the default command (Docker exec form).
    pub fn cmd<I, S>(&self, args: I) -> Result<Self>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let args = args.into_iter().map(Into::into).collect::<Vec<_>>();
        let dockerfile_commands = vec![format_exec_form("CMD", &args)];
        self.append_layer(
            dockerfile_commands,
            ImageDockerfileCommandsOptions::default(),
        )
    }

    /// Override the default shell (Docker exec form).
    pub fn shell<I, S>(&self, args: I) -> Result<Self>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let args = args.into_iter().map(Into::into).collect::<Vec<_>>();
        let dockerfile_commands = vec![format_exec_form("SHELL", &args)];
        self.append_layer(
            dockerfile_commands,
            ImageDockerfileCommandsOptions::default(),
        )
    }

    /// Extend an image with arbitrary Dockerfile-like commands.
    ///
    /// Each call creates a new Image layer that will be built sequentially.
    /// The provided options apply only to this layer.
    pub fn dockerfile_commands(
        &self,
        commands: Vec<String>,
        options: ImageDockerfileCommandsOptions,
    ) -> Result<Self> {
        self.append_layer(commands, options)
    }

    fn append_layer(
        &self,
        commands: Vec<String>,
        options: ImageDockerfileCommandsOptions,
    ) -> Result<Self> {
        self.append_layer_with_context(commands, Vec::new(), options)
    }

    fn append_layer_with_context(
        &self,
        commands: Vec<String>,
        context_files: Vec<ImageContextFile>,
        options: ImageDockerfileCommandsOptions,
    ) -> Result<Self> {
        if commands.is_empty() && context_files.is_empty() {
            return Ok(self.clone());
        }
        let tag = self.tag.clone();
        let mut base_image_id = self.base_image_id.clone();

        if tag.is_none() && base_image_id.is_none() {
            if let Some(existing_id) = &self.id {
                base_image_id = Some(existing_id.clone());
            } else {
                return Err(Error::Invalid(
                    "image has no base tag or image id; use Image::from_registry or Image::from_id"
                        .to_string(),
                ));
            }
        }

        validate_dockerfile_commands(&commands, !context_files.is_empty())?;

        let new_layer = ImageLayer {
            commands,
            context_files,
            env: options.env,
            secrets: options.secrets,
            gpu: options.gpu,
            force_build: options.force_build,
        };

        let mut layers = self.layers.clone();
        layers.push(new_layer);

        Ok(Self {
            id: None,
            tag,
            base_image_id,
            layers,
            image_registry_config: self.image_registry_config.clone(),
        })
    }

    /// Eagerly build the image on Modal.
    pub async fn build(&mut self, client: &mut ModalClient, app: &App) -> Result<()> {
        if self.id.is_some() {
            return Ok(());
        }

        let base_tag = self.tag.clone();
        let base_image_id = self.base_image_id.clone();
        if base_tag.is_none() && base_image_id.is_none() {
            return Err(Error::Invalid(
                "image has no base tag or image id; use Image::from_registry or Image::from_id"
                    .to_string(),
            ));
        }

        for layer in &self.layers {
            validate_dockerfile_commands(&layer.commands, !layer.context_files.is_empty())?;
        }

        let mut current_image_id: Option<String> = None;
        let builder_version = client.image_builder_version();

        for (index, layer) in self.layers.iter().enumerate() {
            let merged_secrets =
                merge_env_into_secrets(client, &app.environment, &layer.env, &layer.secrets)
                    .await?;
            let secret_ids = merged_secrets
                .iter()
                .map(|secret| secret.id().to_string())
                .collect::<Vec<String>>();

            let gpu_config = match &layer.gpu {
                Some(gpu) => Some(parse_gpu_config(gpu)?),
                None => None,
            };

            let (dockerfile_commands, base_images) = if index == 0 {
                if let Some(tag) = base_tag.as_ref() {
                    let mut commands = Vec::with_capacity(layer.commands.len() + 1);
                    commands.push(format!("FROM {}", tag));
                    commands.extend(layer.commands.iter().cloned());
                    (commands, Vec::new())
                } else if let Some(base_id) = base_image_id.as_ref() {
                    let mut commands = Vec::with_capacity(layer.commands.len() + 1);
                    commands.push("FROM base".to_string());
                    commands.extend(layer.commands.iter().cloned());
                    let base_image = BaseImage {
                        docker_tag: "base".to_string(),
                        image_id: base_id.clone(),
                    };
                    (commands, vec![base_image])
                } else {
                    return Err(Error::Invalid(
                        "missing base tag or image id for image build".to_string(),
                    ));
                }
            } else {
                let mut commands = Vec::with_capacity(layer.commands.len() + 1);
                commands.push("FROM base".to_string());
                commands.extend(layer.commands.iter().cloned());
                let base_image = BaseImage {
                    docker_tag: "base".to_string(),
                    image_id: current_image_id
                        .as_ref()
                        .ok_or_else(|| Error::Invalid("missing base image id".to_string()))?
                        .to_string(),
                };
                (commands, vec![base_image])
            };

            let response = client
                .inner_mut()
                .image_get_or_create(ImageGetOrCreateRequest {
                    image: Some(ImageProto {
                        dockerfile_commands,
                        base_images,
                        context_files: layer.context_files.clone(),
                        secret_ids,
                        gpu_config,
                        image_registry_config: self.image_registry_config.clone(),
                        ..Default::default()
                    }),
                    app_id: app.id.clone(),
                    builder_version: builder_version.clone(),
                    force_build: layer.force_build || force_build_from_env(),
                    ..Default::default()
                })
                .await?
                .into_inner();

            let mut result = response.result;

            if result.as_ref().map(|r| r.status) == Some(0) || result.is_none() {
                let mut last_entry_id = String::new();
                loop {
                    let mut stream = client
                        .inner_mut()
                        .image_join_streaming(ImageJoinStreamingRequest {
                            image_id: response.image_id.clone(),
                            timeout: 55.0,
                            last_entry_id: last_entry_id.clone(),
                            include_logs_for_finished: false,
                        })
                        .await?
                        .into_inner();

                    while let Some(item) = stream.message().await? {
                        if output_enabled() {
                            for log in &item.task_logs {
                                let entry = OutputLogEntry::from_task_logs(log);
                                write_output(&entry)?;
                            }
                        }
                        if !item.entry_id.is_empty() {
                            last_entry_id = item.entry_id.clone();
                        }
                        if let Some(item_result) = item.result
                            && item_result.status != 0
                        {
                            result = Some(item_result);
                            break;
                        }
                    }

                    if result.is_some() {
                        break;
                    }
                }
            }

            let result = result.ok_or_else(|| {
                Error::Remote("image build result missing from server".to_string())
            })?;

            match result.status() {
                GenericStatus::Failure => {
                    return Err(Error::Remote(format!(
                        "Image build for {} failed: {}",
                        response.image_id, result.exception
                    )));
                }
                GenericStatus::Terminated => {
                    return Err(Error::Remote(format!(
                        "Image build for {} terminated due to external shut-down",
                        response.image_id
                    )));
                }
                GenericStatus::Timeout => {
                    return Err(Error::Remote(format!(
                        "Image build for {} timed out",
                        response.image_id
                    )));
                }
                GenericStatus::Success => {}
                GenericStatus::Unspecified => {
                    return Err(Error::Remote(format!(
                        "Image build for {} returned unspecified status",
                        response.image_id
                    )));
                }
                GenericStatus::InitFailure
                | GenericStatus::InternalFailure
                | GenericStatus::IdleTimeout => {
                    return Err(Error::Remote(format!(
                        "Image build for {} failed with status {:?}",
                        response.image_id,
                        result.status()
                    )));
                }
            }

            current_image_id = Some(response.image_id);
        }

        self.id = current_image_id;
        Ok(())
    }
}

/// Options for Image::dockerfile_commands.
#[derive(Debug, Clone, Default)]
pub struct ImageDockerfileCommandsOptions {
    /// Environment variables to set in the build environment.
    pub env: HashMap<String, String>,
    /// Secrets that will be made available as environment variables to this layer's build environment.
    pub secrets: Vec<Secret>,
    /// GPU reservation for this layer's build environment (e.g. "A100", "T4:2").
    pub gpu: Option<String>,
    /// Ignore cached builds for this layer.
    pub force_build: bool,
}

#[derive(Debug, Clone, Default)]
struct ImageLayer {
    commands: Vec<String>,
    context_files: Vec<ImageContextFile>,
    env: HashMap<String, String>,
    secrets: Vec<Secret>,
    gpu: Option<String>,
    force_build: bool,
}

/// Namespaced image operations for ModalClient.
pub struct ImageService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> ImageService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
    }

    /// Create an Image reference from an ID.
    pub async fn from_id(&mut self, image_id: &str) -> Result<Image> {
        let response = self
            .client
            .inner_mut()
            .image_from_id(ImageFromIdRequest {
                image_id: image_id.to_string(),
            })
            .await
            .map_err(map_image_not_found_error)?
            .into_inner();

        Ok(Image::from_id(response.image_id))
    }

    /// Delete an image by ID.
    pub async fn delete(&mut self, image_id: &str) -> Result<()> {
        self.client
            .inner_mut()
            .image_delete(ImageDeleteRequest {
                image_id: image_id.to_string(),
            })
            .await
            .map_err(map_image_not_found_error)?;

        Ok(())
    }

    /// Create an Image from a public registry tag.
    pub fn from_registry(&mut self, tag: impl Into<String>) -> Image {
        Image::from_registry(tag)
    }

    /// Create an Image from a Debian slim base tag.
    pub fn debian_slim(&mut self) -> Image {
        Image::debian_slim()
    }

    /// Create an Image from a registry tag with optional auth and Python bootstrap settings.
    pub fn from_registry_with_options(
        &mut self,
        tag: impl Into<String>,
        options: ImageFromRegistryOptions,
    ) -> Result<Image> {
        Image::from_registry_with_options(tag, options)
    }
}

fn image_registry_config_from_auth(auth: ImageRegistryAuth) -> ImageRegistryConfig {
    match auth {
        ImageRegistryAuth::StaticCredentials { secret_id } => ImageRegistryConfig {
            registry_auth_type: RegistryAuthType::StaticCreds as i32,
            secret_id,
        },
        ImageRegistryAuth::Aws { secret_id } => ImageRegistryConfig {
            registry_auth_type: RegistryAuthType::Aws as i32,
            secret_id,
        },
        ImageRegistryAuth::Gcp { secret_id } => ImageRegistryConfig {
            registry_auth_type: RegistryAuthType::Gcp as i32,
            secret_id,
        },
    }
}

fn validate_dockerfile_commands(commands: &[String], allow_local_copy: bool) -> Result<()> {
    for command in commands {
        let trimmed = command.trim().to_uppercase();
        if trimmed.starts_with("COPY ") && !trimmed.starts_with("COPY --FROM=") && !allow_local_copy
        {
            return Err(Error::Invalid(
                "COPY commands that copy from local context are not yet supported.".to_string(),
            ));
        }
    }
    Ok(())
}

fn python_bootstrap_command(version: Option<&str>) -> Result<String> {
    let version = normalize_python_version(version)?;
    let install = match version {
        Some(version) => format!(
            "apt-get update && (apt-get install -y python{version} python{version}-venv python3-pip || apt-get install -y python3 python3-pip python3-venv) && rm -rf /var/lib/apt/lists/*"
        ),
        None => {
            "apt-get update && apt-get install -y python3 python3-pip python3-venv && rm -rf /var/lib/apt/lists/*".to_string()
        }
    };
    Ok(format!(
        "{install} && if command -v python3 >/dev/null 2>&1; then ln -sf $(command -v python3) /usr/local/bin/python; fi"
    ))
}

fn normalize_python_version(version: Option<&str>) -> Result<Option<String>> {
    let Some(version) = version else {
        return Ok(None);
    };
    let trimmed = version.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if !trimmed.starts_with('3') || !trimmed.chars().all(|ch| ch.is_ascii_digit() || ch == '.') {
        return Err(Error::Invalid(format!(
            "unsupported python version '{trimmed}'; expected a 3.x version string"
        )));
    }
    Ok(Some(trimmed.to_string()))
}

fn context_hash(path: &Path, bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(path.to_string_lossy().as_bytes());
    hasher.update([0]);
    hasher.update(bytes);
    let digest = hasher.finalize();
    format!("{digest:x}")[..16].to_string()
}

fn build_context_file(path: &Path, bytes: &[u8], scope: &str) -> ImageContextFile {
    let hash = context_hash(path, bytes);
    let filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .map(sanitize_context_component)
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "input".to_string());
    ImageContextFile {
        filename: format!("modalrs-context/{scope}-{hash}-{filename}"),
        data: bytes.to_vec(),
    }
}

fn sanitize_context_component(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

fn normalize_relative_context_path(path: &Path) -> Result<String> {
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => {
                parts.push(part.to_string_lossy().replace('\\', "/"));
            }
            Component::CurDir => {}
            _ => {
                return Err(Error::Invalid(format!(
                    "unsupported relative path component in {}",
                    path.display()
                )));
            }
        }
    }
    if parts.is_empty() {
        return Err(Error::Invalid(
            "empty relative path is not supported".to_string(),
        ));
    }
    Ok(parts.join("/"))
}

fn walk_local_files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        let mut entries = fs::read_dir(&path)
            .map_err(|err| Error::Invalid(format!("failed to read {}: {err}", path.display())))?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|err| Error::Invalid(format!("failed to read {}: {err}", path.display())))?;
        entries.sort_by_key(|entry| entry.path());
        for entry in entries {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.is_file() {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

fn directory_context_hash(paths: &[PathBuf]) -> String {
    let mut hasher = Sha256::new();
    for path in paths {
        hasher.update(path.to_string_lossy().as_bytes());
        hasher.update([0]);
    }
    let digest = hasher.finalize();
    format!("{digest:x}")[..16].to_string()
}

fn normalize_container_path(path: &str) -> Result<String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(Error::Invalid("container path cannot be empty".to_string()));
    }

    let mut parts = Vec::new();
    for part in trimmed.replace('\\', "/").split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err(Error::Invalid(format!(
                "container path '{trimmed}' cannot contain '..'"
            )));
        }
        parts.push(part.to_string());
    }
    if parts.is_empty() {
        return Ok("/".to_string());
    }
    Ok(format!("/{}", parts.join("/")))
}

fn join_container_paths(base: &str, suffix: &str) -> String {
    let base = if base.trim().is_empty() {
        "/"
    } else {
        base.trim()
    };
    if base == "/" {
        return format!("/{}", suffix.trim_start_matches('/'));
    }
    format!(
        "{}/{}",
        base.trim_end_matches('/'),
        suffix.trim_start_matches('/')
    )
}

fn normalize_file_copy_target(local_path: &Path, remote_path: &str) -> Result<String> {
    let normalized_remote = normalize_container_path(remote_path)?;
    if remote_path.trim().ends_with('/') || normalized_remote == "/" {
        let file_name = local_path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| {
                Error::Invalid(format!(
                    "local file {} does not have a valid UTF-8 filename",
                    local_path.display()
                ))
            })?;
        return Ok(join_container_paths(&normalized_remote, file_name));
    }
    Ok(normalized_remote)
}

fn ensure_trailing_slash(path: &str) -> String {
    if path == "/" || path.ends_with('/') {
        path.to_string()
    } else {
        format!("{path}/")
    }
}

fn format_copy_command(source: &str, destination: &str) -> String {
    format!(
        "COPY [\"{}\", \"{}\"]",
        json_escape(source),
        json_escape(destination)
    )
}

fn json_escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn shell_quote(value: &str) -> String {
    if value.is_empty() {
        return "''".to_string();
    }

    if value.chars().all(is_shell_safe_char) {
        return value.to_string();
    }

    let escaped = value.replace('\'', "'\"'\"'");
    format!("'{}'", escaped)
}

fn is_shell_safe_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(c, '_' | '@' | '%' | '+' | '=' | ':' | ',' | '.' | '/' | '-')
}

fn shell_join(values: &[String]) -> String {
    values
        .iter()
        .map(|value| shell_quote(value))
        .collect::<Vec<_>>()
        .join(" ")
}

fn format_exec_form(keyword: &str, args: &[String]) -> String {
    let args_str = if args.is_empty() {
        String::new()
    } else {
        args.iter()
            .map(|arg| format!("\"{}\"", arg))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!("{keyword} [{args_str}]")
}

fn parse_gpu_config(gpu: &str) -> Result<GpuConfig> {
    let mut gpu_type = gpu.trim();
    let mut count: u32 = 1;

    if let Some((type_part, count_part)) = gpu_type.split_once(':') {
        gpu_type = type_part;
        count = count_part
            .parse::<u32>()
            .map_err(|_| Error::Invalid(format!("invalid GPU count: {}", count_part)))?;
        if count < 1 {
            return Err(Error::Invalid(format!(
                "invalid GPU count: {}, value must be positive",
                count_part
            )));
        }
    }

    Ok(GpuConfig {
        count,
        gpu_type: gpu_type.to_uppercase(),
        ..Default::default()
    })
}

fn force_build_from_env() -> bool {
    match std::env::var("MODAL_FORCE_BUILD") {
        Ok(value) => {
            let value = value.trim().to_lowercase();
            matches!(value.as_str(), "1" | "true" | "yes" | "on")
        }
        Err(_) => false,
    }
}

fn map_image_not_found_error(status: tonic::Status) -> Error {
    // Go/JS treat "Could not find image with ID" as a NotFound condition for parity.
    if status.code() == tonic::Code::FailedPrecondition
        && status.message().contains("Could not find image with ID")
    {
        Error::Status(tonic::Status::not_found(status.message().to_string()))
    } else {
        Error::Status(status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn validate_dockerfile_commands_rejects_copy_from_local() {
        let commands = vec!["COPY . /app".to_string()];
        let err = validate_dockerfile_commands(&commands, false).unwrap_err();
        match err {
            Error::Invalid(_) => {}
            _ => panic!("expected invalid error"),
        }
    }

    #[test]
    fn validate_dockerfile_commands_allows_copy_from() {
        let commands = vec!["COPY --FROM=base /src /dest".to_string()];
        validate_dockerfile_commands(&commands, false).unwrap();
    }

    #[test]
    fn validate_dockerfile_commands_allows_local_copy_when_context_is_present() {
        let commands = vec!["COPY [\"ctx/file.txt\", \"/app/file.txt\"]".to_string()];
        validate_dockerfile_commands(&commands, true).unwrap();
    }

    #[test]
    fn parse_gpu_config_accepts_type_only() {
        let config = parse_gpu_config("A100").unwrap();
        assert_eq!(config.gpu_type, "A100");
        assert_eq!(config.count, 1);
    }

    #[test]
    fn parse_gpu_config_accepts_type_and_count() {
        let config = parse_gpu_config("T4:2").unwrap();
        assert_eq!(config.gpu_type, "T4");
        assert_eq!(config.count, 2);
    }

    #[test]
    fn parse_gpu_config_rejects_invalid_count() {
        let err = parse_gpu_config("T4:0").unwrap_err();
        match err {
            Error::Invalid(_) => {}
            _ => panic!("expected invalid error"),
        }
    }

    #[test]
    fn image_not_found_mapping_maps_failed_precondition_to_not_found() {
        let status = tonic::Status::failed_precondition("Could not find image with ID: im-123");
        let err = map_image_not_found_error(status);
        match err {
            Error::Status(status) => assert_eq!(status.code(), tonic::Code::NotFound),
            other => panic!("expected Error::Status, got: {other:?}"),
        }
    }

    #[test]
    fn image_not_found_mapping_leaves_other_failed_precondition_untouched() {
        let status = tonic::Status::failed_precondition("some other failure");
        let err = map_image_not_found_error(status);
        match err {
            Error::Status(status) => assert_eq!(status.code(), tonic::Code::FailedPrecondition),
            other => panic!("expected Error::Status, got: {other:?}"),
        }
    }

    #[test]
    fn registry_auth_helpers_set_image_registry_config() {
        let secret = Secret::new("st-123", Some("registry".to_string()));

        let image = Image::from_registry_with_static_credentials("private.example/app:1", &secret);
        assert_eq!(image.tag.as_deref(), Some("private.example/app:1"));
        assert_eq!(
            image.image_registry_config,
            Some(ImageRegistryConfig {
                registry_auth_type: RegistryAuthType::StaticCreds as i32,
                secret_id: "st-123".to_string(),
            })
        );

        let image = Image::from_aws_ecr(
            "123456789012.dkr.ecr.us-east-1.amazonaws.com/app:1",
            &secret,
        );
        assert_eq!(
            image
                .image_registry_config
                .as_ref()
                .map(|config| config.registry_auth_type),
            Some(RegistryAuthType::Aws as i32)
        );

        let image =
            Image::from_gcp_artifact_registry("us-docker.pkg.dev/project/repo/app:1", &secret);
        assert_eq!(
            image
                .image_registry_config
                .as_ref()
                .map(|config| config.registry_auth_type),
            Some(RegistryAuthType::Gcp as i32)
        );
    }

    #[test]
    fn from_registry_with_options_applies_auth_and_python_bootstrap() {
        let image = Image::from_registry_with_options(
            "ubuntu:22.04",
            ImageFromRegistryOptions {
                registry_auth: Some(ImageRegistryAuth::StaticCredentials {
                    secret_id: "st-123".to_string(),
                }),
                add_python: Some("3.11".to_string()),
            },
        )
        .unwrap();

        assert_eq!(
            image.image_registry_config,
            Some(ImageRegistryConfig {
                registry_auth_type: RegistryAuthType::StaticCreds as i32,
                secret_id: "st-123".to_string(),
            })
        );
        let commands = &image.layers.last().unwrap().commands;
        assert!(
            commands
                .iter()
                .any(|command| command.contains("python3.11"))
        );
    }

    #[test]
    fn debian_slim_uses_default_tag() {
        let image = Image::debian_slim();
        assert_eq!(image.tag.as_deref(), Some(DEFAULT_DEBIAN_SLIM_TAG));
    }

    #[test]
    fn run_commands_adds_run_lines() {
        let image = Image::from_registry("python:3.12")
            .run_commands(["echo hello", "ls -la"])
            .unwrap();
        let commands = &image.layers.last().unwrap().commands;
        assert_eq!(
            commands,
            &vec!["RUN echo hello".to_string(), "RUN ls -la".to_string()]
        );
    }

    #[test]
    fn run_commands_allows_base_image_id() {
        let image = Image::from_id("im-123")
            .run_commands(["echo hello"])
            .unwrap();
        assert_eq!(image.base_image_id.as_deref(), Some("im-123"));
        assert!(image.tag.is_none());
        assert!(image.id.is_none());
        let commands = &image.layers.last().unwrap().commands;
        assert_eq!(commands, &vec!["RUN echo hello".to_string()]);
    }

    #[test]
    fn apt_install_adds_update_and_install() {
        let image = Image::from_registry("debian:bookworm")
            .apt_install(["git", "curl"])
            .unwrap();
        let commands = &image.layers.last().unwrap().commands;
        assert_eq!(
            commands,
            &vec![(
                "RUN apt-get update && apt-get install -y git curl && rm -rf /var/lib/apt/lists/*"
                    .to_string()
            )]
        );
    }

    #[test]
    fn pip_install_adds_pip_command() {
        let image = Image::from_registry("python:3.12")
            .pip_install(["rich", "httpx"])
            .unwrap();
        let commands = &image.layers.last().unwrap().commands;
        assert_eq!(
            commands,
            &vec!["RUN python3 -m pip install rich httpx".to_string()]
        );
    }

    #[test]
    fn pip_install_from_requirements_adds_copy_context_and_run() {
        let root = unique_temp_dir("modal-rs-image-requirements");
        let requirements = root.join("requirements.txt");
        fs::write(&requirements, "rich==13.7.1\n").unwrap();

        let image = Image::from_registry("python:3.12")
            .pip_install_from_requirements(&requirements)
            .unwrap();
        let layer = image.layers.last().unwrap();
        assert_eq!(layer.context_files.len(), 1);
        assert_eq!(layer.commands.len(), 2);
        assert!(layer.commands[0].starts_with("COPY [\"modalrs-context/requirements-"));
        assert!(layer.commands[1].starts_with("RUN python3 -m pip install -r "));

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn add_local_file_adds_context_file_and_copy_command() {
        let root = unique_temp_dir("modal-rs-image-file-copy");
        let local = root.join("config.json");
        fs::write(&local, "{\"ok\":true}\n").unwrap();

        let image = Image::from_registry("python:3.12")
            .add_local_file(&local, "/app/")
            .unwrap();
        let layer = image.layers.last().unwrap();
        assert_eq!(layer.context_files.len(), 1);
        assert_eq!(layer.commands.len(), 1);
        assert!(layer.commands[0].contains("/app/config.json"));
        assert!(
            layer.context_files[0]
                .filename
                .starts_with("modalrs-context/file-")
        );

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn add_local_dir_adds_context_files_and_copy_command() {
        let root = unique_temp_dir("modal-rs-image-dir-copy");
        let local_dir = root.join("src");
        fs::create_dir_all(local_dir.join("nested")).unwrap();
        fs::write(local_dir.join("main.py"), "print('ok')\n").unwrap();
        fs::write(local_dir.join("nested/utils.py"), "VALUE = 1\n").unwrap();

        let image = Image::from_registry("python:3.12")
            .add_local_dir(&local_dir, "/workspace")
            .unwrap();
        let layer = image.layers.last().unwrap();
        assert_eq!(layer.commands.len(), 1);
        assert!(layer.commands[0].contains("/workspace/"));
        assert_eq!(layer.context_files.len(), 2);
        assert!(
            layer
                .context_files
                .iter()
                .all(|file| file.filename.starts_with("modalrs-context/dir-"))
        );

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn normalize_container_path_normalizes_and_rejects_parent_segments() {
        assert_eq!(
            normalize_container_path("app/config").unwrap(),
            "/app/config"
        );
        assert_eq!(
            normalize_container_path("/app//nested/").unwrap(),
            "/app/nested"
        );
        assert!(normalize_container_path("../outside").is_err());
    }

    #[test]
    fn with_force_build_marks_all_layers() {
        let image = Image::from_registry("python:3.12")
            .run_commands(["echo hi"])
            .unwrap()
            .with_force_build();
        assert!(image.layers.iter().all(|layer| layer.force_build));
    }

    #[test]
    fn with_force_build_promotes_from_id_to_buildable_layer() {
        let image = Image::from_id("im-123").with_force_build();
        assert!(image.id.is_none());
        assert_eq!(image.base_image_id.as_deref(), Some("im-123"));
        assert_eq!(image.layers.len(), 1);
        assert!(image.layers[0].force_build);
    }

    #[test]
    fn apt_install_noops_on_empty() {
        let image = Image::from_registry("debian:bookworm")
            .apt_install(Vec::<String>::new())
            .unwrap();
        assert_eq!(image.layers.len(), 1);
        assert!(image.layers.last().unwrap().commands.is_empty());
    }

    #[test]
    fn env_adds_env_lines_with_quoting() {
        let image = Image::from_registry("python:3.12")
            .env([("APP_ENV", "prod"), ("GREETING", "hello world")])
            .unwrap();
        let commands = &image.layers.last().unwrap().commands;
        assert_eq!(
            commands,
            &vec![
                "ENV APP_ENV=prod".to_string(),
                "ENV GREETING='hello world'".to_string(),
            ]
        );
    }

    #[test]
    fn workdir_sets_workdir() {
        let image = Image::from_registry("python:3.12").workdir("/app").unwrap();
        let commands = &image.layers.last().unwrap().commands;
        assert_eq!(commands, &vec!["WORKDIR /app".to_string()]);
    }

    #[test]
    fn entrypoint_sets_entrypoint() {
        let image = Image::from_registry("python:3.12")
            .entrypoint(["python", "main.py"])
            .unwrap();
        let commands = &image.layers.last().unwrap().commands;
        assert_eq!(
            commands,
            &vec!["ENTRYPOINT [\"python\", \"main.py\"]".to_string()]
        );
    }

    #[test]
    fn cmd_sets_cmd() {
        let image = Image::from_registry("python:3.12")
            .cmd(["python", "app.py"])
            .unwrap();
        let commands = &image.layers.last().unwrap().commands;
        assert_eq!(commands, &vec!["CMD [\"python\", \"app.py\"]".to_string()]);
    }

    #[test]
    fn shell_sets_shell() {
        let image = Image::from_registry("python:3.12")
            .shell(["/bin/bash", "-lc"])
            .unwrap();
        let commands = &image.layers.last().unwrap().commands;
        assert_eq!(
            commands,
            &vec!["SHELL [\"/bin/bash\", \"-lc\"]".to_string()]
        );
    }

    fn unique_temp_dir(prefix: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("{prefix}-{}-{}", std::process::id(), nanos));
        fs::create_dir_all(&path).unwrap();
        path
    }
}
