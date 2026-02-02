//! Modal Dict abstraction.

use std::collections::HashMap;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::{SystemTime, UNIX_EPOCH};

use futures_util::Stream;
use serde::{Serialize, de::DeserializeOwned};
use tonic::Streaming;

use crate::api::{
    DictClearRequest, DictContainsRequest, DictContentsRequest, DictDeleteRequest, DictEntry,
    DictGetOrCreateRequest, DictGetRequest, DictLenRequest, DictListRequest, DictPopRequest,
    DictUpdateRequest, ListPagination, ObjectCreationType,
};
use crate::client::ModalClient;
use crate::error::{Error, Result};
use crate::pickle;

/// Represents a Modal Dict.
#[derive(Debug, Clone)]
pub struct Dict {
    client: ModalClient,
    id: String,
    name: Option<String>,
}

impl Dict {
    /// Create a Dict reference from an ID.
    pub(crate) fn new(client: ModalClient, id: impl Into<String>, name: Option<String>) -> Self {
        Self {
            client,
            id: id.into(),
            name,
        }
    }

    /// Get the dict ID.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Get the dict name, if known.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Get the value associated with the key (pickle-encoded).
    ///
    /// Keys and values are pickle-encoded for compatibility with Python SDK.
    /// Use [`get_raw`](Self::get_raw) for raw byte access.
    pub async fn get<T: DeserializeOwned>(&mut self, key: &str) -> Result<Option<T>> {
        let key_bytes = pickle::encode_string_proto4(key)?;
        let response = self
            .client
            .inner_mut()
            .dict_get(DictGetRequest {
                dict_id: self.id.clone(),
                key: key_bytes,
            })
            .await?
            .into_inner();

        if response.found {
            match response.value {
                Some(bytes) => Ok(Some(pickle::decode(&bytes)?)),
                None => Ok(None),
            }
        } else {
            Ok(None)
        }
    }

    /// Get the raw value bytes associated with a raw key.
    ///
    /// This bypasses pickle encoding - use for advanced interop scenarios.
    pub async fn get_raw(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        let response = self
            .client
            .inner_mut()
            .dict_get(DictGetRequest {
                dict_id: self.id.clone(),
                key: key.to_vec(),
            })
            .await?
            .into_inner();

        if response.found {
            Ok(response.value)
        } else {
            Ok(None)
        }
    }

    /// Check if the dict contains the key (pickle-encoded).
    pub async fn contains(&mut self, key: &str) -> Result<bool> {
        let key_bytes = pickle::encode_string_proto4(key)?;
        let response = self
            .client
            .inner_mut()
            .dict_contains(DictContainsRequest {
                dict_id: self.id.clone(),
                key: key_bytes,
            })
            .await?
            .into_inner();

        Ok(response.found)
    }

    /// Get the number of items in the dict.
    pub async fn len(&mut self) -> Result<u64> {
        let response = self
            .client
            .inner_mut()
            .dict_len(DictLenRequest {
                dict_id: self.id.clone(),
            })
            .await?
            .into_inner();

        Ok(response.len as u64)
    }

    /// Clear all items from the dict.
    pub async fn clear(&mut self) -> Result<()> {
        self.client
            .inner_mut()
            .dict_clear(DictClearRequest {
                dict_id: self.id.clone(),
            })
            .await?;
        Ok(())
    }

    /// Remove and return the value associated with the key (pickle-encoded).
    pub async fn pop<T: DeserializeOwned>(&mut self, key: &str) -> Result<Option<T>> {
        let key_bytes = pickle::encode_string_proto4(key)?;
        let response = self
            .client
            .inner_mut()
            .dict_pop(DictPopRequest {
                dict_id: self.id.clone(),
                key: key_bytes,
            })
            .await?
            .into_inner();

        if response.found {
            match response.value {
                Some(bytes) => Ok(Some(pickle::decode(&bytes)?)),
                None => Ok(None),
            }
        } else {
            Ok(None)
        }
    }

    /// Set a value for a key (pickle-encoded).
    ///
    /// Keys and values are pickle-encoded for compatibility with Python SDK.
    /// Use [`put_raw`](Self::put_raw) for raw byte access.
    pub async fn put<V: Serialize>(&mut self, key: &str, value: &V) -> Result<()> {
        let key_bytes = pickle::encode_string_proto4(key)?;
        let value_bytes = pickle::encode(value)?;
        self.update_raw([(key_bytes, value_bytes)]).await
    }

    /// Set a raw key-value pair (no pickle encoding).
    pub async fn put_raw(&mut self, key: &[u8], value: Vec<u8>) -> Result<()> {
        self.update_raw([(key.to_vec(), value)]).await
    }

    /// Update the dict with multiple key-value pairs (pickle-encoded).
    pub async fn update<V: Serialize>(&mut self, updates: HashMap<String, V>) -> Result<()> {
        let encoded: Result<Vec<(Vec<u8>, Vec<u8>)>> = updates
            .into_iter()
            .map(|(k, v)| {
                let key_bytes = pickle::encode_string_proto4(&k)?;
                let value_bytes = pickle::encode(&v)?;
                Ok((key_bytes, value_bytes))
            })
            .collect();
        self.update_raw(encoded?).await
    }

    /// Update the dict with raw key-value byte pairs.
    pub async fn update_raw(
        &mut self,
        entries: impl IntoIterator<Item = (Vec<u8>, Vec<u8>)>,
    ) -> Result<()> {
        let updates_proto: Vec<DictEntry> = entries
            .into_iter()
            .map(|(key, value)| DictEntry { key, value })
            .collect();

        self.client
            .inner_mut()
            .dict_update(DictUpdateRequest {
                dict_id: self.id.clone(),
                updates: updates_proto,
                if_not_exists: false,
            })
            .await?;
        Ok(())
    }

    /// Stream the contents of the dict.
    pub async fn contents(&mut self) -> Result<DictContentsStream> {
        let stream = self
            .client
            .inner_mut()
            .dict_contents(DictContentsRequest {
                dict_id: self.id.clone(),
                keys: true,
                values: true,
            })
            .await?
            .into_inner();

        Ok(DictContentsStream { inner: stream })
    }
}

/// Stream of dict entries.
pub struct DictContentsStream {
    inner: Streaming<DictEntry>,
}

impl Stream for DictContentsStream {
    type Item = Result<(Vec<u8>, Vec<u8>)>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        match Pin::new(&mut self.inner).poll_next(cx) {
            Poll::Ready(Some(Ok(entry))) => Poll::Ready(Some(Ok((entry.key, entry.value)))),
            Poll::Ready(Some(Err(status))) => Poll::Ready(Some(Err(Error::Status(status)))),
            Poll::Ready(None) => Poll::Ready(None),
            Poll::Pending => Poll::Pending,
        }
    }
}

/// Options for creating a dict.
#[derive(Debug, Clone, Default)]
pub struct DictCreateOptions {
    /// If true, create the dict if it doesn't exist.
    pub create_if_missing: bool,
}

impl DictCreateOptions {
    /// Create options with `create_if_missing` set to true.
    pub fn create_if_missing() -> Self {
        Self {
            create_if_missing: true,
        }
    }
}

/// Options for referencing a dict by name.
pub type DictFromNameOptions = DictCreateOptions;

/// Options for deleting a dict.
#[derive(Debug, Clone, Default)]
pub struct DictDeleteOptions {
    /// If true, ignore missing dicts.
    pub allow_missing: bool,
}

impl DictDeleteOptions {
    /// Allow delete to succeed if the dict is missing.
    pub fn allow_missing() -> Self {
        Self {
            allow_missing: true,
        }
    }
}

/// Metadata for a listed Dict.
#[derive(Debug, Clone)]
pub struct DictInfo {
    /// The dict ID.
    pub id: String,
    /// The dict name, when available.
    pub name: Option<String>,
    /// When the dict was created (Unix timestamp seconds).
    pub created_at: Option<f64>,
    /// Who created the dict.
    pub created_by: Option<String>,
}

impl DictInfo {
    /// Convert this list entry into a Dict handle.
    pub fn dict(&self, client: ModalClient) -> Dict {
        Dict::new(client, self.id.clone(), self.name.clone())
    }
}

/// Options for listing dicts.
#[derive(Debug, Clone, Default)]
pub struct DictListOptions {
    /// Optional maximum number of dicts to return.
    pub max_objects: Option<i32>,
    /// Optional filter for creation time (Unix timestamp seconds).
    pub created_before: Option<f64>,
}

impl DictListOptions {
    /// Limit the number of dicts returned.
    pub fn with_max_objects(mut self, max_objects: i32) -> Self {
        self.max_objects = Some(max_objects);
        self
    }

    /// Filter dicts created before the given Unix timestamp.
    pub fn with_created_before(mut self, created_before: f64) -> Self {
        self.created_before = Some(created_before);
        self
    }
}

/// Namespaced dict operations for ModalClient.
pub struct DictService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> DictService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
    }

    /// Reference a Dict by name.
    pub async fn from_name(
        &mut self,
        name: &str,
        environment: &str,
        options: DictFromNameOptions,
    ) -> Result<Dict> {
        let creation_type = if options.create_if_missing {
            ObjectCreationType::CreateIfMissing
        } else {
            ObjectCreationType::Unspecified
        };

        let response = self
            .client
            .inner_mut()
            .dict_get_or_create(DictGetOrCreateRequest {
                deployment_name: name.to_string(),
                environment_name: environment.to_string(),
                object_creation_type: creation_type as i32,
                data: vec![],
            })
            .await?
            .into_inner();

        Ok(Dict::new(
            self.client.clone(),
            response.dict_id,
            Some(name.to_string()),
        ))
    }

    /// Create or get a Dict by name.
    pub async fn create(
        &mut self,
        name: &str,
        environment: &str,
        options: DictCreateOptions,
    ) -> Result<Dict> {
        self.from_name(name, environment, options).await
    }

    /// Delete a named Dict.
    pub async fn delete(
        &mut self,
        name: &str,
        environment: &str,
        options: DictDeleteOptions,
    ) -> Result<()> {
        let dict = match self
            .from_name(name, environment, DictFromNameOptions::default())
            .await
        {
            Ok(dict) => dict,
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
            .dict_delete(DictDeleteRequest {
                dict_id: dict.id().to_string(),
            })
            .await?;

        Ok(())
    }

    /// List dicts in the given environment.
    pub async fn list(
        &mut self,
        environment: &str,
        options: DictListOptions,
    ) -> Result<Vec<DictInfo>> {
        if let Some(max_objects) = options.max_objects
            && max_objects < 0
        {
            return Err(Error::Invalid("max_objects cannot be negative".to_string()));
        }

        let mut dicts = Vec::new();
        let mut created_before = options
            .created_before
            .unwrap_or_else(current_timestamp_secs);

        loop {
            let remaining = options
                .max_objects
                .map(|max| max.saturating_sub(dicts.len() as i32));
            let max_page_size = match remaining {
                Some(0) => break,
                Some(remaining) => remaining.clamp(1, 100),
                None => 100,
            };

            let response = self
                .client
                .inner_mut()
                .dict_list(DictListRequest {
                    environment_name: environment.to_string(),
                    pagination: Some(ListPagination {
                        max_objects: max_page_size,
                        created_before,
                    }),
                })
                .await?
                .into_inner();

            if response.dicts.is_empty() {
                break;
            }

            for item in response.dicts.iter() {
                dicts.push(dict_info_from_item(item));
            }

            let last_created_at = response.dicts.last().and_then(dict_created_at);

            if response.dicts.len() < max_page_size as usize {
                break;
            }

            match last_created_at {
                Some(timestamp) => created_before = timestamp,
                None => break,
            }
        }

        if let Some(max_objects) = options.max_objects {
            dicts.truncate(max_objects as usize);
        }

        Ok(dicts)
    }
}

fn dict_created_at(item: &crate::api::dict_list_response::DictInfo) -> Option<f64> {
    let created_at = item
        .metadata
        .as_ref()
        .and_then(|meta| meta.creation_info.as_ref())
        .map(|info| info.created_at)
        .filter(|value| *value > 0.0);

    let fallback = if item.created_at > 0.0 {
        Some(item.created_at)
    } else {
        None
    };

    created_at.or(fallback)
}

fn dict_info_from_item(item: &crate::api::dict_list_response::DictInfo) -> DictInfo {
    let metadata_name = item
        .metadata
        .as_ref()
        .map(|meta| meta.name.as_str())
        .filter(|name| !name.is_empty())
        .map(|name| name.to_string());

    let label_name = if item.name.is_empty() {
        None
    } else {
        Some(item.name.clone())
    };

    let name = metadata_name.or(label_name);

    let created_at = dict_created_at(item);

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

    DictInfo {
        id: item.dict_id.clone(),
        name,
        created_at,
        created_by,
    }
}

fn current_timestamp_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

#[cfg(test)]
mod tests {
    use super::dict_info_from_item;
    use crate::api::{CreationInfo, DictMetadata, dict_list_response};

    #[test]
    fn dict_info_prefers_metadata_name() {
        let item = dict_list_response::DictInfo {
            name: "fallback".to_string(),
            dict_id: "di-1".to_string(),
            metadata: Some(DictMetadata {
                name: "primary".to_string(),
                creation_info: None,
            }),
            created_at: 0.0,
        };
        let info = dict_info_from_item(&item);
        assert_eq!(info.name.as_deref(), Some("primary"));
    }

    #[test]
    fn dict_info_falls_back_to_label() {
        let item = dict_list_response::DictInfo {
            name: "fallback".to_string(),
            dict_id: "di-1".to_string(),
            metadata: Some(DictMetadata {
                name: "".to_string(),
                creation_info: None,
            }),
            created_at: 0.0,
        };
        let info = dict_info_from_item(&item);
        assert_eq!(info.name.as_deref(), Some("fallback"));
    }

    #[test]
    fn dict_info_uses_creation_info_when_present() {
        let item = dict_list_response::DictInfo {
            dict_id: "di-1".to_string(),
            created_at: 1.0,
            name: "dict".to_string(),
            metadata: Some(DictMetadata {
                name: "dict".to_string(),
                creation_info: Some(CreationInfo {
                    created_at: 42.0,
                    created_by: "tester".to_string(),
                }),
            }),
        };
        let info = dict_info_from_item(&item);
        assert_eq!(info.created_at, Some(42.0));
        assert_eq!(info.created_by.as_deref(), Some("tester"));
    }

    #[test]
    fn dict_info_falls_back_to_item_created_at() {
        let item = dict_list_response::DictInfo {
            dict_id: "di-1".to_string(),
            created_at: 2.0,
            name: "dict".to_string(),
            metadata: Some(DictMetadata {
                name: "dict".to_string(),
                creation_info: Some(CreationInfo {
                    created_at: 0.0,
                    created_by: "".to_string(),
                }),
            }),
        };
        let info = dict_info_from_item(&item);
        assert_eq!(info.created_at, Some(2.0));
        assert_eq!(info.created_by, None);
    }
}
