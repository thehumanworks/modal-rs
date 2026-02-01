//! Modal Secret abstraction.

use std::collections::HashMap;

use crate::api::{
    ListPagination, ObjectCreationType, SecretDeleteRequest, SecretGetOrCreateRequest,
    SecretListRequest,
};
use crate::client::ModalClient;
use crate::error::{Error, Result};
use std::time::{SystemTime, UNIX_EPOCH};

/// Represents a Modal Secret.
#[derive(Debug, Clone)]
pub struct Secret {
    id: String,
    name: Option<String>,
}

impl Secret {
    /// Create a Secret reference from an ID.
    pub(crate) fn new(id: impl Into<String>, name: Option<String>) -> Self {
        Self {
            id: id.into(),
            name,
        }
    }

    /// Get the secret ID.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Get the secret name, if known.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }
}

/// Options for looking up a named secret.
#[derive(Debug, Clone, Default)]
pub struct SecretFromNameOptions {
    /// Required keys that must exist in the secret.
    pub required_keys: Vec<String>,
}

impl SecretFromNameOptions {
    /// Set required keys.
    pub fn with_required_keys(mut self, keys: Vec<String>) -> Self {
        self.required_keys = keys;
        self
    }
}

/// Options for creating an ephemeral secret from a key/value map.
#[derive(Debug, Clone, Default)]
pub struct SecretFromMapOptions {}

/// Options for deleting a secret.
#[derive(Debug, Clone, Default)]
pub struct SecretDeleteOptions {
    /// If true, ignore missing secrets.
    pub allow_missing: bool,
}

impl SecretDeleteOptions {
    /// Allow delete to succeed if the secret is missing.
    pub fn allow_missing() -> Self {
        Self {
            allow_missing: true,
        }
    }
}

/// Metadata for a listed Secret.
#[derive(Debug, Clone)]
pub struct SecretInfo {
    /// The secret ID.
    pub id: String,
    /// The secret name, when available.
    pub name: Option<String>,
    /// When the secret was created (Unix timestamp seconds).
    pub created_at: Option<f64>,
    /// Who created the secret.
    pub created_by: Option<String>,
    /// When the secret was last used (Unix timestamp seconds).
    pub last_used_at: Option<f64>,
}

impl SecretInfo {
    /// Convert this list entry into a Secret handle.
    pub fn secret(&self) -> Secret {
        Secret::new(self.id.clone(), self.name.clone())
    }
}

/// Options for listing secrets.
#[derive(Debug, Clone, Default)]
pub struct SecretListOptions {
    /// Optional maximum number of secrets to return.
    pub max_objects: Option<i32>,
    /// Optional filter for creation time (Unix timestamp seconds).
    pub created_before: Option<f64>,
}

impl SecretListOptions {
    /// Limit the number of secrets returned.
    pub fn with_max_objects(mut self, max_objects: i32) -> Self {
        self.max_objects = Some(max_objects);
        self
    }

    /// Filter secrets created before the given Unix timestamp.
    pub fn with_created_before(mut self, created_before: f64) -> Self {
        self.created_before = Some(created_before);
        self
    }
}

/// Namespaced secret operations for ModalClient.
pub struct SecretService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> SecretService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
    }

    /// Reference a Secret by its name.
    pub async fn from_name(
        &mut self,
        name: &str,
        environment: &str,
        options: SecretFromNameOptions,
    ) -> Result<Secret> {
        let response = self
            .client
            .inner_mut()
            .secret_get_or_create(SecretGetOrCreateRequest {
                deployment_name: name.to_string(),
                environment_name: environment.to_string(),
                required_keys: options.required_keys,
                ..Default::default()
            })
            .await
            .map_err(map_secret_required_keys_error)?
            .into_inner();

        Ok(Secret::new(response.secret_id, Some(name.to_string())))
    }

    /// Create a Secret from a map of key-value pairs.
    pub async fn from_map(
        &mut self,
        env: HashMap<String, String>,
        environment: &str,
        _options: SecretFromMapOptions,
    ) -> Result<Secret> {
        let response = self
            .client
            .inner_mut()
            .secret_get_or_create(SecretGetOrCreateRequest {
                object_creation_type: ObjectCreationType::Ephemeral as i32,
                env_dict: env,
                environment_name: environment.to_string(),
                ..Default::default()
            })
            .await?
            .into_inner();

        Ok(Secret::new(response.secret_id, None))
    }

    /// Create or update a named Secret from a map of key-value pairs.
    pub async fn upsert(
        &mut self,
        name: &str,
        env: HashMap<String, String>,
        environment: &str,
    ) -> Result<Secret> {
        if name.trim().is_empty() {
            return Err(Error::Invalid("secret name cannot be empty".to_string()));
        }

        let response = self
            .client
            .inner_mut()
            .secret_get_or_create(SecretGetOrCreateRequest {
                deployment_name: name.to_string(),
                environment_name: environment.to_string(),
                env_dict: env,
                ..Default::default()
            })
            .await?
            .into_inner();

        Ok(Secret::new(response.secret_id, Some(name.to_string())))
    }

    /// Delete a named Secret.
    pub async fn delete(
        &mut self,
        name: &str,
        environment: &str,
        options: SecretDeleteOptions,
    ) -> Result<()> {
        let secret = match self
            .from_name(name, environment, SecretFromNameOptions::default())
            .await
        {
            Ok(secret) => secret,
            Err(err) => {
                if options.allow_missing
                    && let crate::error::Error::Status(status) = &err
                    && status.code() == tonic::Code::NotFound
                {
                    return Ok(());
                }
                return Err(err);
            }
        };

        self.client
            .inner_mut()
            .secret_delete(SecretDeleteRequest {
                secret_id: secret.id().to_string(),
            })
            .await?;

        Ok(())
    }

    /// List secrets in the given environment.
    pub async fn list(
        &mut self,
        environment: &str,
        options: SecretListOptions,
    ) -> Result<Vec<SecretInfo>> {
        if let Some(max_objects) = options.max_objects
            && max_objects < 0
        {
            return Err(Error::Invalid("max_objects cannot be negative".to_string()));
        }

        let mut secrets = Vec::new();
        let mut created_before = options
            .created_before
            .unwrap_or_else(current_timestamp_secs);

        loop {
            let remaining = options
                .max_objects
                .map(|max| max.saturating_sub(secrets.len() as i32));
            let max_page_size = match remaining {
                Some(0) => break,
                Some(remaining) => remaining.clamp(1, 100),
                None => 100,
            };

            let response = self
                .client
                .inner_mut()
                .secret_list(SecretListRequest {
                    environment_name: environment.to_string(),
                    pagination: Some(ListPagination {
                        max_objects: max_page_size,
                        created_before,
                    }),
                })
                .await?
                .into_inner();

            if response.items.is_empty() {
                break;
            }

            for item in response.items.iter() {
                secrets.push(secret_info_from_item(item));
            }

            let last_created_at = response
                .items
                .last()
                .and_then(|item| item.metadata.as_ref())
                .and_then(|meta| meta.creation_info.as_ref())
                .map(|info| info.created_at);

            if response.items.len() < max_page_size as usize {
                break;
            }

            match last_created_at {
                Some(timestamp) => created_before = timestamp,
                None => break,
            }
        }

        if let Some(max_objects) = options.max_objects {
            secrets.truncate(max_objects as usize);
        }

        Ok(secrets)
    }
}

/// Merge environment variables into a secrets list by creating an ephemeral secret if needed.
pub async fn merge_env_into_secrets(
    client: &mut ModalClient,
    environment: &str,
    env: &HashMap<String, String>,
    secrets: &[Secret],
) -> Result<Vec<Secret>> {
    let mut merged = secrets.to_vec();
    if !env.is_empty() {
        let mut service = SecretService::new(client);
        let secret = service
            .from_map(env.clone(), environment, SecretFromMapOptions::default())
            .await?;
        merged.push(secret);
    }
    Ok(merged)
}

fn secret_info_from_item(item: &crate::api::SecretListItem) -> SecretInfo {
    let metadata_name = item
        .metadata
        .as_ref()
        .map(|meta| meta.name.as_str())
        .filter(|name| !name.is_empty())
        .map(|name| name.to_string());

    let label_name = if item.label.is_empty() {
        None
    } else {
        Some(item.label.clone())
    };

    let name = metadata_name.or(label_name);

    let created_at = item
        .metadata
        .as_ref()
        .and_then(|meta| meta.creation_info.as_ref())
        .map(|info| info.created_at)
        .filter(|value| *value > 0.0)
        .or(if item.created_at > 0.0 {
            Some(item.created_at)
        } else {
            None
        });

    let created_by = item
        .metadata
        .as_ref()
        .and_then(|meta| meta.creation_info.as_ref())
        .and_then(|info| {
            if info.created_by.is_empty() {
                None
            } else {
                Some(info.created_by.clone())
            }
        });

    let last_used_at = if item.last_used_at > 0.0 {
        Some(item.last_used_at)
    } else {
        None
    };

    SecretInfo {
        id: item.secret_id.clone(),
        name,
        created_at,
        created_by,
        last_used_at,
    }
}

fn current_timestamp_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

fn map_secret_required_keys_error(status: tonic::Status) -> Error {
    // Go/JS treat "Secret is missing key" as a NotFound condition for parity.
    if status.code() == tonic::Code::FailedPrecondition
        && status.message().contains("Secret is missing key")
    {
        Error::Status(tonic::Status::not_found(status.message().to_string()))
    } else {
        Error::Status(status)
    }
}

#[cfg(test)]
mod tests {
    use super::map_secret_required_keys_error;
    use super::{SecretInfo, SecretListOptions, secret_info_from_item};
    use crate::api::{CreationInfo, SecretListItem, SecretMetadata};
    use crate::error::Error;

    #[test]
    fn secret_info_prefers_metadata_name() {
        let item = SecretListItem {
            label: "fallback".to_string(),
            secret_id: "se-1".to_string(),
            metadata: Some(SecretMetadata {
                name: "primary".to_string(),
                creation_info: None,
            }),
            ..Default::default()
        };
        let info = secret_info_from_item(&item);
        assert_eq!(info.name.as_deref(), Some("primary"));
    }

    #[test]
    fn secret_info_falls_back_to_label() {
        let item = SecretListItem {
            label: "fallback".to_string(),
            secret_id: "se-1".to_string(),
            metadata: Some(SecretMetadata {
                name: "".to_string(),
                creation_info: None,
            }),
            ..Default::default()
        };
        let info = secret_info_from_item(&item);
        assert_eq!(info.name.as_deref(), Some("fallback"));
    }

    #[test]
    fn secret_info_uses_creation_info_when_present() {
        let item = SecretListItem {
            secret_id: "se-1".to_string(),
            created_at: 1.0,
            metadata: Some(SecretMetadata {
                name: "secret".to_string(),
                creation_info: Some(CreationInfo {
                    created_at: 42.0,
                    created_by: "tester".to_string(),
                }),
            }),
            ..Default::default()
        };
        let info = secret_info_from_item(&item);
        assert_eq!(info.created_at, Some(42.0));
        assert_eq!(info.created_by.as_deref(), Some("tester"));
    }

    #[test]
    fn secret_info_falls_back_to_item_created_at() {
        let item = SecretListItem {
            secret_id: "se-1".to_string(),
            created_at: 2.0,
            metadata: Some(SecretMetadata {
                name: "secret".to_string(),
                creation_info: Some(CreationInfo {
                    created_at: 0.0,
                    created_by: "".to_string(),
                }),
            }),
            ..Default::default()
        };
        let info = secret_info_from_item(&item);
        assert_eq!(info.created_at, Some(2.0));
        assert_eq!(info.created_by, None);
    }

    #[test]
    fn secret_list_options_builder_sets_values() {
        let options = SecretListOptions::default()
            .with_max_objects(5)
            .with_created_before(12.0);
        assert_eq!(options.max_objects, Some(5));
        assert_eq!(options.created_before, Some(12.0));
    }

    #[test]
    fn secret_info_secret_roundtrip() {
        let info = SecretInfo {
            id: "se-123".to_string(),
            name: Some("name".to_string()),
            created_at: None,
            created_by: None,
            last_used_at: None,
        };
        let secret = info.secret();
        assert_eq!(secret.id(), "se-123");
        assert_eq!(secret.name(), Some("name"));
    }

    #[test]
    fn required_keys_failed_precondition_is_mapped_to_not_found() {
        let status = tonic::Status::failed_precondition("Secret is missing key: FOO");
        let err = map_secret_required_keys_error(status);
        match err {
            Error::Status(status) => assert_eq!(status.code(), tonic::Code::NotFound),
            other => panic!("expected Error::Status, got: {other:?}"),
        }
    }

    #[test]
    fn other_failed_precondition_is_left_untouched() {
        let status = tonic::Status::failed_precondition("some other failure");
        let err = map_secret_required_keys_error(status);
        match err {
            Error::Status(status) => assert_eq!(status.code(), tonic::Code::FailedPrecondition),
            other => panic!("expected Error::Status, got: {other:?}"),
        }
    }
}
