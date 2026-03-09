//! Modal cluster inspection APIs.

use crate::api::{ClusterGetRequest, ClusterListRequest, ClusterStats};
use crate::client::ModalClient;
use crate::error::{Error, Result};

/// One task member in a Modal cluster.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterNodeInfo {
    pub task_id: String,
}

/// Cluster metadata returned by cluster list/get RPCs.
#[derive(Debug, Clone, PartialEq)]
pub struct ClusterInfo {
    /// Cluster ID.
    pub id: String,
    /// Owning app ID, when present.
    pub app_id: Option<String>,
    /// Cluster task members.
    pub nodes: Vec<ClusterNodeInfo>,
    /// Start timestamp in Unix seconds, when present.
    pub started_at: Option<f64>,
}

/// Options for listing clusters.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClusterListOptions {
    /// Optional environment name filter.
    pub environment_name: Option<String>,
}

impl ClusterListOptions {
    /// Set the environment name for cluster listing.
    pub fn with_environment(mut self, environment_name: impl Into<String>) -> Self {
        self.environment_name = Some(environment_name.into());
        self
    }
}

/// Namespaced cluster operations for `ModalClient`.
pub struct ClusterService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> ClusterService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
    }

    /// List visible clusters.
    pub async fn list(&mut self, options: ClusterListOptions) -> Result<Vec<ClusterInfo>> {
        let response = self
            .client
            .inner_mut()
            .cluster_list(cluster_list_request(options))
            .await?
            .into_inner();

        response
            .clusters
            .iter()
            .map(cluster_info_from_proto)
            .collect()
    }

    /// Fetch one cluster by ID.
    pub async fn get(&mut self, cluster_id: &str) -> Result<ClusterInfo> {
        let cluster_id = required_non_empty("cluster id", cluster_id)?;
        let response = self
            .client
            .inner_mut()
            .cluster_get(ClusterGetRequest {
                cluster_id: cluster_id.to_string(),
            })
            .await?
            .into_inner();

        let cluster = response.cluster.ok_or_else(|| {
            Error::Remote(format!(
                "cluster lookup for '{}' returned no cluster",
                cluster_id
            ))
        })?;

        cluster_info_from_proto(&cluster)
    }
}

fn cluster_list_request(options: ClusterListOptions) -> ClusterListRequest {
    ClusterListRequest {
        environment_name: optional_trimmed(options.environment_name).unwrap_or_default(),
    }
}

fn cluster_info_from_proto(cluster: &ClusterStats) -> Result<ClusterInfo> {
    let id = required_non_empty("cluster id", &cluster.cluster_id)?.to_string();

    Ok(ClusterInfo {
        id,
        app_id: optional_trimmed(Some(cluster.app_id.clone())),
        nodes: cluster
            .task_ids
            .iter()
            .filter_map(|task_id| {
                optional_trimmed(Some(task_id.clone())).map(|task_id| ClusterNodeInfo { task_id })
            })
            .collect(),
        started_at: if cluster.started_at > 0.0 {
            Some(cluster.started_at)
        } else {
            None
        },
    })
}

fn required_non_empty<'a>(label: &str, value: &'a str) -> Result<&'a str> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(Error::Invalid(format!("{label} cannot be empty")));
    }
    Ok(trimmed)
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
        ClusterInfo, ClusterListOptions, ClusterNodeInfo, cluster_info_from_proto,
        cluster_list_request, required_non_empty,
    };
    use crate::api::{ClusterListRequest, ClusterStats};
    use crate::error::Error;

    #[test]
    fn cluster_list_request_trims_environment_name() {
        let request: ClusterListRequest =
            cluster_list_request(ClusterListOptions::default().with_environment(" main "));
        assert_eq!(request.environment_name, "main");
    }

    #[test]
    fn cluster_id_validation_rejects_blank_values() {
        let err = required_non_empty("cluster id", "  ").unwrap_err();
        assert!(matches!(err, Error::Invalid(_)));
        assert!(err.to_string().contains("cluster id cannot be empty"));
    }

    #[test]
    fn cluster_info_mapping_preserves_nodes_and_optional_fields() {
        let info: ClusterInfo = cluster_info_from_proto(&ClusterStats {
            app_id: " ap-1 ".to_string(),
            task_ids: vec!["ta-1".to_string(), "".to_string(), " ta-2 ".to_string()],
            cluster_id: "cl-1".to_string(),
            started_at: 20.0,
        })
        .unwrap();

        assert_eq!(
            info,
            ClusterInfo {
                id: "cl-1".to_string(),
                app_id: Some("ap-1".to_string()),
                nodes: vec![
                    ClusterNodeInfo {
                        task_id: "ta-1".to_string()
                    },
                    ClusterNodeInfo {
                        task_id: "ta-2".to_string()
                    }
                ],
                started_at: Some(20.0),
            }
        );
    }

    #[test]
    fn cluster_info_mapping_requires_cluster_id() {
        let err = cluster_info_from_proto(&ClusterStats {
            app_id: "".to_string(),
            task_ids: vec![],
            cluster_id: "".to_string(),
            started_at: 0.0,
        })
        .unwrap_err();
        assert!(matches!(err, Error::Invalid(_)));
    }
}
