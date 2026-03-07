//! Modal workspace utility APIs.

use std::collections::HashMap;

use futures_util::TryStreamExt;
use prost_types::Timestamp;

use crate::api::{
    WorkspaceBillingReportItem, WorkspaceBillingReportRequest, WorkspaceNameLookupResponse,
};
use crate::client::ModalClient;
use crate::error::Result;

/// Basic metadata about the current workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceLookupInfo {
    /// Deprecated workspace name field, when the server still returns it.
    pub workspace_name: Option<String>,
    /// Preferred username/workspace slug, when present.
    pub username: Option<String>,
}

/// Options for querying workspace billing data.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkspaceBillingReportOptions {
    /// Inclusive start timestamp, when set.
    pub start_timestamp: Option<Timestamp>,
    /// Exclusive end timestamp, when set.
    pub end_timestamp: Option<Timestamp>,
    /// Resolution string accepted by the server (for example `d` or `h`).
    pub resolution: Option<String>,
    /// Tag names to include in the report.
    pub tag_names: Vec<String>,
}

impl WorkspaceBillingReportOptions {
    /// Set the start timestamp.
    pub fn with_start_timestamp(mut self, start_timestamp: Timestamp) -> Self {
        self.start_timestamp = Some(start_timestamp);
        self
    }

    /// Set the end timestamp.
    pub fn with_end_timestamp(mut self, end_timestamp: Timestamp) -> Self {
        self.end_timestamp = Some(end_timestamp);
        self
    }

    /// Set the report resolution.
    pub fn with_resolution(mut self, resolution: impl Into<String>) -> Self {
        self.resolution = Some(resolution.into());
        self
    }

    /// Replace the tag-name filter list.
    pub fn with_tag_names<I, S>(mut self, tag_names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.tag_names = tag_names.into_iter().map(Into::into).collect();
        self
    }
}

/// One line item from a workspace billing report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceBillingReportEntry {
    /// Object ID charged for the interval.
    pub object_id: String,
    /// Human-readable description.
    pub description: String,
    /// Environment name associated with the charge.
    pub environment_name: String,
    /// Billing interval boundary reported by the server.
    pub interval: Option<Timestamp>,
    /// Cost string emitted by the server.
    pub cost: String,
    /// Tags attached to the billed object.
    pub tags: HashMap<String, String>,
}

/// Namespaced workspace operations for `ModalClient`.
pub struct WorkspaceService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> WorkspaceService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
    }

    /// Look up the current workspace name/username for the active credentials.
    pub async fn lookup(&mut self) -> Result<WorkspaceLookupInfo> {
        let response = self
            .client
            .inner_mut()
            .workspace_name_lookup(())
            .await?
            .into_inner();

        Ok(workspace_lookup_info_from_response(&response))
    }

    /// Collect a billing report for the current workspace.
    pub async fn billing_report(
        &mut self,
        options: WorkspaceBillingReportOptions,
    ) -> Result<Vec<WorkspaceBillingReportEntry>> {
        let stream = self
            .client
            .inner_mut()
            .workspace_billing_report(workspace_billing_report_request(options))
            .await?
            .into_inner();

        collect_workspace_billing_report(stream).await
    }
}

fn workspace_billing_report_request(
    options: WorkspaceBillingReportOptions,
) -> WorkspaceBillingReportRequest {
    WorkspaceBillingReportRequest {
        start_timestamp: options.start_timestamp,
        end_timestamp: options.end_timestamp,
        resolution: optional_trimmed(options.resolution).unwrap_or_default(),
        tag_names: options
            .tag_names
            .into_iter()
            .filter_map(|tag| optional_trimmed(Some(tag)))
            .collect(),
    }
}

#[allow(deprecated)]
fn workspace_lookup_info_from_response(
    response: &WorkspaceNameLookupResponse,
) -> WorkspaceLookupInfo {
    WorkspaceLookupInfo {
        workspace_name: optional_trimmed(Some(response.workspace_name.clone())),
        username: optional_trimmed(Some(response.username.clone())),
    }
}

async fn collect_workspace_billing_report<S>(
    mut stream: S,
) -> Result<Vec<WorkspaceBillingReportEntry>>
where
    S: futures_util::TryStream<Ok = WorkspaceBillingReportItem, Error = tonic::Status> + Unpin,
{
    let mut entries = Vec::new();
    while let Some(item) = stream.try_next().await? {
        entries.push(workspace_billing_report_entry_from_item(item));
    }

    Ok(entries)
}

fn workspace_billing_report_entry_from_item(
    item: WorkspaceBillingReportItem,
) -> WorkspaceBillingReportEntry {
    WorkspaceBillingReportEntry {
        object_id: item.object_id,
        description: item.description,
        environment_name: item.environment_name,
        interval: item.interval,
        cost: item.cost,
        tags: item.tags,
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
        WorkspaceBillingReportEntry, WorkspaceBillingReportOptions, WorkspaceLookupInfo,
        collect_workspace_billing_report, workspace_billing_report_request,
        workspace_lookup_info_from_response,
    };
    use crate::api::{WorkspaceBillingReportItem, WorkspaceNameLookupResponse};
    use prost_types::Timestamp;
    use std::collections::HashMap;
    use tokio_stream::iter;

    #[test]
    #[allow(deprecated)]
    fn workspace_lookup_maps_deprecated_and_preferred_fields() {
        let info = workspace_lookup_info_from_response(&WorkspaceNameLookupResponse {
            workspace_name: " modal-team ".to_string(),
            username: " team ".to_string(),
        });

        assert_eq!(
            info,
            WorkspaceLookupInfo {
                workspace_name: Some("modal-team".to_string()),
                username: Some("team".to_string()),
            }
        );
    }

    #[test]
    fn billing_report_request_trims_resolution_and_tags() {
        let request = workspace_billing_report_request(
            WorkspaceBillingReportOptions::default()
                .with_resolution(" d ")
                .with_tag_names([" team ", "", "project "]),
        );

        assert_eq!(request.resolution, "d");
        assert_eq!(
            request.tag_names,
            vec!["team".to_string(), "project".to_string()]
        );
    }

    #[tokio::test]
    async fn billing_report_collects_stream_items() {
        let mut tags = HashMap::new();
        tags.insert("team".to_string(), "sdk".to_string());
        let stream = iter(vec![Ok(WorkspaceBillingReportItem {
            object_id: "ob-1".to_string(),
            description: "sandbox".to_string(),
            environment_name: "main".to_string(),
            interval: Some(Timestamp {
                seconds: 10,
                nanos: 0,
            }),
            cost: "1.23".to_string(),
            tags,
        })]);

        let entries = collect_workspace_billing_report(stream).await.unwrap();
        assert_eq!(
            entries,
            vec![WorkspaceBillingReportEntry {
                object_id: "ob-1".to_string(),
                description: "sandbox".to_string(),
                environment_name: "main".to_string(),
                interval: Some(Timestamp {
                    seconds: 10,
                    nanos: 0,
                }),
                cost: "1.23".to_string(),
                tags: HashMap::from([("team".to_string(), "sdk".to_string())]),
            }]
        );
    }
}
