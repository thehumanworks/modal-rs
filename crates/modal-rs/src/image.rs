//! Modal Image abstraction.
//!
//! Images represent container environments for running Modal functions and sandboxes.

use std::collections::HashMap;

use crate::api::generic_result::GenericStatus;
use crate::api::{
    BaseImage, GpuConfig, Image as ImageProto, ImageDeleteRequest, ImageFromIdRequest,
    ImageGetOrCreateRequest, ImageJoinStreamingRequest, ImageRegistryConfig, RegistryAuthType,
};
use crate::app::App;
use crate::client::ModalClient;
use crate::error::{Error, Result};
use crate::output::{OutputLogEntry, output_enabled, write_output};
use crate::secret::{Secret, merge_env_into_secrets};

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
        if commands.is_empty() {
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

        validate_dockerfile_commands(&commands)?;

        let new_layer = ImageLayer {
            commands,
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
            validate_dockerfile_commands(&layer.commands)?;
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
                        context_files: Vec::new(),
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
}

fn validate_dockerfile_commands(commands: &[String]) -> Result<()> {
    for command in commands {
        let trimmed = command.trim().to_uppercase();
        if trimmed.starts_with("COPY ") && !trimmed.starts_with("COPY --FROM=") {
            return Err(Error::Invalid(
                "COPY commands that copy from local context are not yet supported.".to_string(),
            ));
        }
    }
    Ok(())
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

    #[test]
    fn validate_dockerfile_commands_rejects_copy_from_local() {
        let commands = vec!["COPY . /app".to_string()];
        let err = validate_dockerfile_commands(&commands).unwrap_err();
        match err {
            Error::Invalid(_) => {}
            _ => panic!("expected invalid error"),
        }
    }

    #[test]
    fn validate_dockerfile_commands_allows_copy_from() {
        let commands = vec!["COPY --FROM=base /src /dest".to_string()];
        validate_dockerfile_commands(&commands).unwrap();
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
}
