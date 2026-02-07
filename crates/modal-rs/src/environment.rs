//! Modal Environment listing.

use crate::api::EnvironmentListItem;
use crate::client::ModalClient;
use crate::error::Result;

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

/// Namespaced environment operations for ModalClient.
pub struct EnvironmentService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> EnvironmentService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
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

#[cfg(test)]
mod tests {
    use super::environment_info_from_item;
    use crate::api::EnvironmentListItem;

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
}
