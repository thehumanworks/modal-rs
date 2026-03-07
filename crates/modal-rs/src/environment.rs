//! Modal Environment lifecycle APIs.

use crate::api::{
    EnvironmentCreateRequest, EnvironmentDeleteRequest, EnvironmentGetOrCreateRequest,
    EnvironmentGetOrCreateResponse, EnvironmentListItem, EnvironmentUpdateRequest,
    ObjectCreationType,
};
use crate::client::ModalClient;
use crate::error::{Error, Result};

/// Summary info for a Modal environment.
#[derive(Debug, Clone)]
pub struct EnvironmentInfo {
    /// The environment ID.
    pub id: String,
    /// The environment name.
    pub name: String,
    /// Optional webhook suffix.
    pub webhook_suffix: Option<String>,
    /// Creation time (Unix timestamp seconds), if known.
    pub created_at: Option<f64>,
    /// Whether this environment is the default.
    pub is_default: bool,
    /// Whether this environment is managed.
    pub is_managed: bool,
    /// Max concurrent tasks, if configured.
    pub max_concurrent_tasks: Option<i32>,
    /// Max concurrent GPUs, if configured.
    pub max_concurrent_gpus: Option<i32>,
    /// Current concurrent tasks.
    pub current_concurrent_tasks: i32,
    /// Current concurrent GPUs.
    pub current_concurrent_gpus: i32,
}

/// Metadata returned by environment get-or-create operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvironmentMetadataInfo {
    /// The environment ID.
    pub id: String,
    /// The environment name.
    pub name: String,
    /// Resolved image builder version, if configured.
    pub image_builder_version: Option<String>,
    /// Resolved webhook suffix, if configured.
    pub webhook_suffix: Option<String>,
}

/// Options for updating an environment.
#[derive(Debug, Clone, Default)]
pub struct EnvironmentUpdateOptions {
    /// Rename the environment.
    pub name: Option<String>,
    /// Update the webhook suffix.
    pub webhook_suffix: Option<String>,
    /// Update the max concurrent tasks cap.
    pub max_concurrent_tasks: Option<i32>,
    /// Update the max concurrent GPU cap.
    pub max_concurrent_gpus: Option<i32>,
}

impl EnvironmentUpdateOptions {
    /// Rename the environment.
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Set the webhook suffix.
    pub fn with_webhook_suffix(mut self, webhook_suffix: impl Into<String>) -> Self {
        self.webhook_suffix = Some(webhook_suffix.into());
        self
    }

    /// Set the max concurrent task cap.
    pub fn with_max_concurrent_tasks(mut self, max_concurrent_tasks: i32) -> Self {
        self.max_concurrent_tasks = Some(max_concurrent_tasks);
        self
    }

    /// Set the max concurrent GPU cap.
    pub fn with_max_concurrent_gpus(mut self, max_concurrent_gpus: i32) -> Self {
        self.max_concurrent_gpus = Some(max_concurrent_gpus);
        self
    }
}

/// Namespaced environment operations for ModalClient.
pub struct EnvironmentService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> EnvironmentService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
    }

    /// Create a new environment.
    pub async fn create(&mut self, name: &str) -> Result<()> {
        self.client
            .inner_mut()
            .environment_create(environment_create_request(name)?)
            .await?;
        Ok(())
    }

    /// Get or create an environment by name.
    pub async fn get_or_create(&mut self, name: &str) -> Result<EnvironmentMetadataInfo> {
        let response = self
            .client
            .inner_mut()
            .environment_get_or_create(environment_get_or_create_request(name)?)
            .await?
            .into_inner();

        Ok(environment_metadata_info_from_response(&response))
    }

    /// List environments in the current workspace.
    pub async fn list(&mut self) -> Result<Vec<EnvironmentInfo>> {
        let response = self
            .client
            .inner_mut()
            .environment_list(())
            .await?
            .into_inner();

        Ok(response
            .items
            .iter()
            .map(environment_info_from_item)
            .collect())
    }

    /// Update environment metadata and limits.
    pub async fn update(
        &mut self,
        current_name: &str,
        options: EnvironmentUpdateOptions,
    ) -> Result<EnvironmentInfo> {
        let response = self
            .client
            .inner_mut()
            .environment_update(environment_update_request(current_name, options)?)
            .await?
            .into_inner();

        Ok(environment_info_from_item(&response))
    }

    /// Delete an environment by name.
    pub async fn delete(&mut self, name: &str) -> Result<()> {
        self.client
            .inner_mut()
            .environment_delete(environment_delete_request(name)?)
            .await?;
        Ok(())
    }
}

fn environment_create_request(name: &str) -> Result<EnvironmentCreateRequest> {
    Ok(EnvironmentCreateRequest {
        name: required_name("environment name", name)?,
    })
}

fn environment_delete_request(name: &str) -> Result<EnvironmentDeleteRequest> {
    Ok(EnvironmentDeleteRequest {
        name: required_name("environment name", name)?,
    })
}

fn environment_get_or_create_request(name: &str) -> Result<EnvironmentGetOrCreateRequest> {
    Ok(EnvironmentGetOrCreateRequest {
        deployment_name: required_name("environment name", name)?,
        object_creation_type: ObjectCreationType::CreateIfMissing as i32,
    })
}

fn environment_update_request(
    current_name: &str,
    options: EnvironmentUpdateOptions,
) -> Result<EnvironmentUpdateRequest> {
    let EnvironmentUpdateOptions {
        name,
        webhook_suffix,
        max_concurrent_tasks,
        max_concurrent_gpus,
    } = options;

    Ok(EnvironmentUpdateRequest {
        current_name: required_name("current environment name", current_name)?,
        name: optional_trimmed(name),
        web_suffix: optional_trimmed(webhook_suffix),
        max_concurrent_tasks,
        max_concurrent_gpus,
    })
}

fn environment_metadata_info_from_response(
    response: &EnvironmentGetOrCreateResponse,
) -> EnvironmentMetadataInfo {
    let metadata = response.metadata.as_ref();
    let settings = metadata.and_then(|metadata| metadata.settings.as_ref());

    EnvironmentMetadataInfo {
        id: response.environment_id.clone(),
        name: metadata
            .map(|metadata| metadata.name.clone())
            .filter(|name| !name.is_empty())
            .unwrap_or_default(),
        image_builder_version: settings
            .map(|settings| settings.image_builder_version.clone())
            .filter(|value| !value.is_empty()),
        webhook_suffix: settings
            .map(|settings| settings.webhook_suffix.clone())
            .filter(|value| !value.is_empty()),
    }
}

fn environment_info_from_item(item: &EnvironmentListItem) -> EnvironmentInfo {
    EnvironmentInfo {
        id: item.environment_id.clone(),
        name: item.name.clone(),
        webhook_suffix: if item.webhook_suffix.is_empty() {
            None
        } else {
            Some(item.webhook_suffix.clone())
        },
        created_at: if item.created_at > 0.0 {
            Some(item.created_at)
        } else {
            None
        },
        is_default: item.default,
        is_managed: item.is_managed,
        max_concurrent_tasks: item.max_concurrent_tasks,
        max_concurrent_gpus: item.max_concurrent_gpus,
        current_concurrent_tasks: item.current_concurrent_tasks,
        current_concurrent_gpus: item.current_concurrent_gpus,
    }
}

fn required_name(label: &str, value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        Err(Error::Invalid(format!("{label} cannot be empty")))
    } else {
        Ok(trimmed.to_string())
    }
}

fn optional_trimmed(value: Option<String>) -> Option<String> {
    value.and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{
        EnvironmentMetadataInfo, EnvironmentUpdateOptions, environment_create_request,
        environment_delete_request, environment_get_or_create_request, environment_info_from_item,
        environment_metadata_info_from_response, environment_update_request,
    };
    use crate::api::{
        EnvironmentGetOrCreateResponse, EnvironmentListItem, EnvironmentMetadata,
        EnvironmentSettings, ObjectCreationType,
    };

    #[test]
    fn environment_info_maps_optional_fields() {
        let item = EnvironmentListItem {
            name: "main".to_string(),
            webhook_suffix: "".to_string(),
            created_at: 0.0,
            default: true,
            is_managed: false,
            environment_id: "env-123".to_string(),
            max_concurrent_tasks: Some(12),
            max_concurrent_gpus: None,
            current_concurrent_tasks: 3,
            current_concurrent_gpus: 1,
        };

        let info = environment_info_from_item(&item);
        assert_eq!(info.id, "env-123");
        assert_eq!(info.name, "main");
        assert_eq!(info.webhook_suffix, None);
        assert_eq!(info.created_at, None);
        assert!(info.is_default);
        assert!(!info.is_managed);
        assert_eq!(info.max_concurrent_tasks, Some(12));
        assert_eq!(info.max_concurrent_gpus, None);
        assert_eq!(info.current_concurrent_tasks, 3);
        assert_eq!(info.current_concurrent_gpus, 1);
    }

    #[test]
    fn create_request_trims_name() {
        let request = environment_create_request(" dev ").unwrap();
        assert_eq!(request.name, "dev");
    }

    #[test]
    fn delete_request_trims_name() {
        let request = environment_delete_request(" dev ").unwrap();
        assert_eq!(request.name, "dev");
    }

    #[test]
    fn get_or_create_request_uses_create_if_missing() {
        let request = environment_get_or_create_request("dev").unwrap();
        assert_eq!(request.deployment_name, "dev");
        assert_eq!(
            request.object_creation_type,
            ObjectCreationType::CreateIfMissing as i32
        );
    }

    #[test]
    fn metadata_response_maps_settings() {
        let info = environment_metadata_info_from_response(&EnvironmentGetOrCreateResponse {
            environment_id: "env-123".to_string(),
            metadata: Some(EnvironmentMetadata {
                name: "dev".to_string(),
                settings: Some(EnvironmentSettings {
                    image_builder_version: "2024.10".to_string(),
                    webhook_suffix: "".to_string(),
                }),
            }),
        });

        assert_eq!(
            info,
            EnvironmentMetadataInfo {
                id: "env-123".to_string(),
                name: "dev".to_string(),
                image_builder_version: Some("2024.10".to_string()),
                webhook_suffix: None,
            }
        );
    }

    #[test]
    fn update_request_maps_optional_fields() {
        let request = environment_update_request(
            "dev",
            EnvironmentUpdateOptions::default()
                .with_name(" dev-next ")
                .with_webhook_suffix(" hooks ")
                .with_max_concurrent_tasks(12),
        )
        .unwrap();

        assert_eq!(request.current_name, "dev");
        assert_eq!(request.name.as_deref(), Some("dev-next"));
        assert_eq!(request.web_suffix.as_deref(), Some("hooks"));
        assert_eq!(request.max_concurrent_tasks, Some(12));
        assert_eq!(request.max_concurrent_gpus, None);
    }
}
