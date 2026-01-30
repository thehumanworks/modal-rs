//! Modal Image abstraction.
//!
//! Images represent container environments for running Modal functions and sandboxes.

use std::collections::HashMap;

use crate::api::generic_result::GenericStatus;
use crate::api::{
    BaseImage, GpuConfig, Image as ImageProto, ImageFromIdRequest, ImageGetOrCreateRequest,
    ImageDeleteRequest, ImageJoinStreamingRequest,
};
use crate::app::App;
use crate::client::ModalClient;
use crate::error::{Error, Result};
use crate::secret::{Secret, merge_env_into_secrets};

/// Represents a Modal container image.
///
/// Images can be referenced by ID (for existing images) or constructed
/// using builder methods for custom images.
///
/// # Example
///
/// ```rust,no_run
/// use modal_rs::Image;
///
/// // Reference an existing image by ID
/// let image = Image::from_id("im-VLtrWlNmZ1eU0l2L2sKbHQ");
/// ```
#[derive(Debug, Clone)]
pub struct Image {
    id: Option<String>,
    tag: Option<String>,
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
            layers: Vec::new(),
            image_registry_config: None,
        }
    }

    /// Create an Image from a public registry tag.
    pub fn from_registry(tag: impl Into<String>) -> Self {
        Self {
            id: None,
            tag: Some(tag.into()),
            layers: vec![ImageLayer::default()],
            image_registry_config: None,
        }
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

    /// Extend an image with arbitrary Dockerfile-like commands.
    ///
    /// Each call creates a new Image layer that will be built sequentially.
    /// The provided options apply only to this layer.
    pub fn dockerfile_commands(
        &self,
        commands: Vec<String>,
        options: ImageDockerfileCommandsOptions,
    ) -> Result<Self> {
        if commands.is_empty() {
            return Ok(self.clone());
        }

        if self.tag.is_none() {
            return Err(Error::Invalid(
                "image has no base tag; use Image::from_registry".to_string(),
            ));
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
            tag: self.tag.clone(),
            layers,
            image_registry_config: self.image_registry_config.clone(),
        })
    }

    /// Eagerly build the image on Modal.
    pub async fn build(&mut self, client: &mut ModalClient, app: &App) -> Result<()> {
        if self.id.is_some() {
            return Ok(());
        }

        let tag = self.tag.clone().ok_or_else(|| {
            Error::Invalid("image has no base tag; use Image::from_registry".to_string())
        })?;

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
                let mut commands = Vec::with_capacity(layer.commands.len() + 1);
                commands.push(format!("FROM {}", tag));
                commands.extend(layer.commands.iter().cloned());
                (commands, Vec::new())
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
                        if !item.entry_id.is_empty() {
                            last_entry_id = item.entry_id.clone();
                        }
                        if let Some(item_result) = item.result {
                            if item_result.status != 0 {
                                result = Some(item_result);
                                break;
                            }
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
}
