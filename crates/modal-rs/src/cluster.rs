//! Modal multi-node cluster inspection APIs.

use crate::api::{ClusterGetRequest, ClusterListRequest, ClusterStats};
use crate::client::ModalClient;
use crate::error::{Error, Result};

/// Cluster metadata from `ClusterList` / `ClusterGet`.
#[derive(Debug, Clone, PartialEq)]
pub struct ClusterInfo {
    pub cluster_id: String,
    pub app_id: String,
    pub task_ids: Vec<String>,
    pub started_at: Option<f64>,
}

/// Namespaced cluster operations for `ModalClient`.
pub struct ClusterService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> ClusterService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
    }

    /// List running clusters for an environment.
    pub async fn list(&mut self, environment: &str) -> Result<Vec<ClusterInfo>> {
        let response = self
            .client
            .inner_mut()
            .cluster_list(ClusterListRequest {
                environment_name: environment.to_string(),
            })
            .await?
            .into_inner();

        Ok(response
            .clusters
            .into_iter()
            .map(cluster_info_from_proto)
            .collect())
    }

    /// Read one cluster by ID.
    pub async fn get(&mut self, cluster_id: &str) -> Result<ClusterInfo> {
        let cluster_id = non_empty(cluster_id, "cluster id")?;
        let response = self
            .client
            .inner_mut()
            .cluster_get(ClusterGetRequest { cluster_id })
            .await?
            .into_inner();
        let cluster = response.cluster.ok_or_else(|| {
            Error::Invalid("cluster response missing cluster payload".to_string())
        })?;
        Ok(cluster_info_from_proto(cluster))
    }
}

fn cluster_info_from_proto(cluster: ClusterStats) -> ClusterInfo {
    ClusterInfo {
        cluster_id: cluster.cluster_id,
        app_id: cluster.app_id,
        task_ids: cluster.task_ids,
        started_at: if cluster.started_at > 0.0 {
            Some(cluster.started_at)
        } else {
            None
        },
    }
}

fn non_empty(value: &str, label: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        Err(Error::Invalid(format!("{label} cannot be empty")))
    } else {
        Ok(trimmed.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::{cluster_info_from_proto, non_empty};
    use crate::api::ClusterStats;
    use crate::error::Error;

    #[test]
    fn cluster_info_maps_started_at_zero_to_none() {
        let info = cluster_info_from_proto(ClusterStats {
            app_id: "ap-1".to_string(),
            task_ids: vec!["ta-1".to_string(), "ta-2".to_string()],
            cluster_id: "cs-1".to_string(),
            started_at: 0.0,
        });
        assert_eq!(info.cluster_id, "cs-1");
        assert_eq!(info.app_id, "ap-1");
        assert_eq!(info.task_ids, vec!["ta-1".to_string(), "ta-2".to_string()]);
        assert_eq!(info.started_at, None);
    }

    #[test]
    fn non_empty_rejects_blank_values() {
        let err = non_empty("  ", "cluster id").unwrap_err();
        assert!(matches!(err, Error::Invalid(_)));
    }
}
