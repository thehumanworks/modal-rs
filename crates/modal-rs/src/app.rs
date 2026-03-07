//! Modal App abstraction.

use std::collections::HashMap;

use crate::api::{
    AppCreateRequest, AppDeployRequest, AppDeployResponse, AppDeployVisibility,
    AppDeploymentHistory, AppDeploymentHistoryRequest, AppGetLayoutRequest, AppGetLogsRequest,
    AppGetObjectsItem, AppGetObjectsRequest, AppGetOrCreateRequest, AppGetTagsRequest,
    AppListRequest, AppPublishRequest, AppPublishResponse, AppRollbackRequest,
    AppSetObjectsRequest, AppSetTagsRequest, AppState, AppStopRequest, AppStopSource, CommitInfo,
    FileDescriptor, ObjectCreationType, TaskLogsBatch, Warning, app_list_response, object,
};
use crate::client::{AppOptions, ModalClient};
use crate::error::{Error, Result};
use tokio::time::{Duration, sleep};
use tonic::Streaming;

/// Represents a Modal application.
#[derive(Debug, Clone)]
pub struct App {
    /// The unique identifier for the app (e.g., "ap-xxx")
    pub id: String,
    /// The app name
    pub name: String,
    /// The environment name (e.g., "main")
    pub environment: String,
}

impl App {
    /// Create a new App instance
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        environment: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            environment: environment.into(),
        }
    }
}

/// Options for creating an app.
#[derive(Debug, Clone)]
pub struct AppCreateOptions {
    /// Optional description/label for the app.
    pub description: Option<String>,
    /// Additional metadata tags for the app.
    pub tags: HashMap<String, String>,
    /// Initial state for the app (default: APP_STATE_UNSPECIFIED).
    pub app_state: AppState,
}

impl Default for AppCreateOptions {
    fn default() -> Self {
        Self {
            description: None,
            tags: HashMap::new(),
            app_state: AppState::Unspecified,
        }
    }
}

impl AppCreateOptions {
    /// Set the description.
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Add a tag entry.
    pub fn with_tag(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.tags.insert(key.into(), value.into());
        self
    }

    /// Replace all tags with the provided map.
    pub fn with_tags(mut self, tags: HashMap<String, String>) -> Self {
        self.tags = tags;
        self
    }

    /// Set the app state.
    pub fn with_state(mut self, app_state: AppState) -> Self {
        self.app_state = app_state;
        self
    }
}

/// Result for app creation helpers.
#[derive(Debug, Clone)]
pub struct AppCreateResult {
    /// The created app.
    pub app: App,
    /// URL to the app page, when available.
    pub app_page_url: String,
    /// URL to the app logs, when available.
    pub app_logs_url: String,
}

/// Options for listing apps in an environment.
#[derive(Debug, Clone, Default)]
pub struct AppListOptions {}

/// Summary info for a listed Modal app.
#[derive(Debug, Clone)]
pub struct AppInfo {
    /// The app ID.
    pub id: String,
    /// The app name.
    pub name: String,
    /// The environment name used for the query.
    pub environment: String,
    /// Optional description/label attached to the app.
    pub description: Option<String>,
    /// Current lifecycle state.
    pub state: AppState,
    /// Creation timestamp, if known.
    pub created_at: Option<f64>,
    /// Stop timestamp, if known.
    pub stopped_at: Option<f64>,
    /// Current running task count.
    pub running_tasks: i32,
}

impl AppInfo {
    /// Convert this list entry into a lightweight app handle.
    pub fn app(&self) -> App {
        App::new(self.id.clone(), self.name.clone(), self.environment.clone())
    }
}

/// Options for deploying an app.
#[derive(Debug, Clone)]
pub struct AppDeployOptions {
    /// Deployment name.
    pub name: String,
    /// Optional object entity namespace.
    pub object_entity: Option<String>,
    /// Visibility for the deployment.
    pub visibility: AppDeployVisibility,
    /// Optional deployment tag.
    pub tag: Option<String>,
}

impl Default for AppDeployOptions {
    fn default() -> Self {
        Self {
            name: String::new(),
            object_entity: None,
            visibility: AppDeployVisibility::Unspecified,
            tag: None,
        }
    }
}

impl AppDeployOptions {
    /// Set the deployment name.
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// Set the deployment object entity.
    pub fn with_object_entity(mut self, object_entity: impl Into<String>) -> Self {
        self.object_entity = Some(object_entity.into());
        self
    }

    /// Set the deployment visibility.
    pub fn with_visibility(mut self, visibility: AppDeployVisibility) -> Self {
        self.visibility = visibility;
        self
    }

    /// Set the deployment tag.
    pub fn with_tag(mut self, tag: impl Into<String>) -> Self {
        self.tag = Some(tag.into());
        self
    }
}

/// Result for app deploy helpers.
#[derive(Debug, Clone)]
pub struct AppDeployResult {
    /// Deployment URL, when returned by the server.
    pub url: String,
}

/// Git commit metadata attached to an app publish or deployment history entry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppCommitInfo {
    pub vcs: Option<String>,
    pub branch: Option<String>,
    pub commit_hash: Option<String>,
    pub commit_timestamp: Option<i64>,
    pub dirty: bool,
    pub author_name: Option<String>,
    pub author_email: Option<String>,
    pub repo_url: Option<String>,
}

impl AppCommitInfo {
    /// Set the VCS name.
    pub fn with_vcs(mut self, vcs: impl Into<String>) -> Self {
        self.vcs = Some(vcs.into());
        self
    }

    /// Set the branch name.
    pub fn with_branch(mut self, branch: impl Into<String>) -> Self {
        self.branch = Some(branch.into());
        self
    }

    /// Set the commit hash.
    pub fn with_commit_hash(mut self, commit_hash: impl Into<String>) -> Self {
        self.commit_hash = Some(commit_hash.into());
        self
    }

    /// Set the commit timestamp.
    pub fn with_commit_timestamp(mut self, commit_timestamp: i64) -> Self {
        self.commit_timestamp = Some(commit_timestamp);
        self
    }

    /// Mark the working tree dirty or clean.
    pub fn with_dirty(mut self, dirty: bool) -> Self {
        self.dirty = dirty;
        self
    }

    /// Set the author name.
    pub fn with_author_name(mut self, author_name: impl Into<String>) -> Self {
        self.author_name = Some(author_name.into());
        self
    }

    /// Set the author email.
    pub fn with_author_email(mut self, author_email: impl Into<String>) -> Self {
        self.author_email = Some(author_email.into());
        self
    }

    /// Set the repository URL.
    pub fn with_repo_url(mut self, repo_url: impl Into<String>) -> Self {
        self.repo_url = Some(repo_url.into());
        self
    }
}

/// Warning categories returned during app publish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppPublishWarningType {
    Unspecified,
    ClientDeprecation,
    ResourceLimit,
    FunctionConfiguration,
    Unknown(i32),
}

/// Warning returned during app publish.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPublishWarning {
    pub warning_type: AppPublishWarningType,
    pub message: String,
}

/// Options for publishing an app.
#[derive(Debug, Clone)]
pub struct AppPublishOptions {
    /// Deployment name.
    pub name: String,
    /// Additional metadata tag to identify a deployment.
    pub deployment_tag: Option<String>,
    /// Published app state.
    pub app_state: AppState,
    /// Mapping from function name to function ID.
    pub function_ids: HashMap<String, String>,
    /// Mapping from class name to class ID.
    pub class_ids: HashMap<String, String>,
    /// Mapping from function ID to definition ID.
    pub definition_ids: HashMap<String, String>,
    /// Roll back to a specific version before publishing, if requested.
    pub rollback_version: Option<u32>,
    /// Optional commit metadata for deployment tracking.
    pub commit_info: Option<AppCommitInfo>,
    /// Additional app tags to attach at publish time.
    pub tags: HashMap<String, String>,
}

impl Default for AppPublishOptions {
    fn default() -> Self {
        Self {
            name: String::new(),
            deployment_tag: None,
            app_state: AppState::Unspecified,
            function_ids: HashMap::new(),
            class_ids: HashMap::new(),
            definition_ids: HashMap::new(),
            rollback_version: None,
            commit_info: None,
            tags: HashMap::new(),
        }
    }
}

impl AppPublishOptions {
    /// Set the deployment name.
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// Set the deployment tag.
    pub fn with_deployment_tag(mut self, deployment_tag: impl Into<String>) -> Self {
        self.deployment_tag = Some(deployment_tag.into());
        self
    }

    /// Set the published app state.
    pub fn with_state(mut self, app_state: AppState) -> Self {
        self.app_state = app_state;
        self
    }

    /// Replace function IDs.
    pub fn with_function_ids(mut self, function_ids: HashMap<String, String>) -> Self {
        self.function_ids = function_ids;
        self
    }

    /// Replace class IDs.
    pub fn with_class_ids(mut self, class_ids: HashMap<String, String>) -> Self {
        self.class_ids = class_ids;
        self
    }

    /// Replace definition IDs.
    pub fn with_definition_ids(mut self, definition_ids: HashMap<String, String>) -> Self {
        self.definition_ids = definition_ids;
        self
    }

    /// Set the rollback version.
    pub fn with_rollback_version(mut self, rollback_version: u32) -> Self {
        self.rollback_version = Some(rollback_version);
        self
    }

    /// Set commit metadata.
    pub fn with_commit_info(mut self, commit_info: AppCommitInfo) -> Self {
        self.commit_info = Some(commit_info);
        self
    }

    /// Replace publish tags.
    pub fn with_tags(mut self, tags: HashMap<String, String>) -> Self {
        self.tags = tags;
        self
    }
}

/// Result for app publish helpers.
#[derive(Debug, Clone)]
pub struct AppPublishResult {
    /// Deployment URL, when returned by the server.
    pub url: String,
    /// Server warnings returned during publish.
    pub warnings: Vec<AppPublishWarning>,
}

/// Deployment history entry for an app.
#[derive(Debug, Clone, PartialEq)]
pub struct AppDeploymentInfo {
    pub app_id: String,
    pub version: u32,
    pub client_version: Option<String>,
    pub deployed_at: Option<f64>,
    pub deployed_by: Option<String>,
    pub deployed_by_avatar_url: Option<String>,
    pub tag: Option<String>,
    pub rollback_version: Option<u32>,
    pub rollback_allowed: bool,
    pub commit_info: Option<AppCommitInfo>,
}

/// Flattened layout metadata for an app.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppLayoutInfo {
    /// Object IDs present in the layout.
    pub object_ids: Vec<String>,
    /// Mapping from function tag to function ID.
    pub function_ids: HashMap<String, String>,
    /// Mapping from class tag to class ID.
    pub class_ids: HashMap<String, String>,
}

/// Kind of object returned by `AppService::get_objects`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppObjectKind {
    Function,
    Mount,
    Class,
    Sandbox,
    Volume,
    Unknown,
}

/// Object metadata returned by `AppService::get_objects`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppObjectInfo {
    pub tag: Option<String>,
    pub object_id: String,
    pub kind: AppObjectKind,
}

/// Options for loading app objects.
#[derive(Debug, Clone)]
pub struct AppGetObjectsOptions {
    pub include_unindexed: bool,
    pub only_class_function: bool,
}

impl Default for AppGetObjectsOptions {
    fn default() -> Self {
        Self {
            include_unindexed: false,
            only_class_function: true,
        }
    }
}

impl AppGetObjectsOptions {
    /// Include unindexed objects in the response.
    pub fn with_include_unindexed(mut self, include_unindexed: bool) -> Self {
        self.include_unindexed = include_unindexed;
        self
    }

    /// Control whether only class/function objects are returned.
    pub fn with_only_class_function(mut self, only_class_function: bool) -> Self {
        self.only_class_function = only_class_function;
        self
    }
}

/// Options for updating app objects.
#[derive(Debug, Clone, Default)]
pub struct AppSetObjectsOptions {
    /// Mapping from object tag to object ID.
    pub indexed_object_ids: HashMap<String, String>,
    /// Unindexed object IDs.
    pub unindexed_object_ids: Vec<String>,
    /// Optional lifecycle promotion to apply with the object update.
    pub new_app_state: Option<AppState>,
}

impl AppSetObjectsOptions {
    /// Replace indexed object IDs.
    pub fn with_indexed_object_ids(mut self, indexed_object_ids: HashMap<String, String>) -> Self {
        self.indexed_object_ids = indexed_object_ids;
        self
    }

    /// Replace unindexed object IDs.
    pub fn with_unindexed_object_ids(mut self, unindexed_object_ids: Vec<String>) -> Self {
        self.unindexed_object_ids = unindexed_object_ids;
        self
    }

    /// Set the new app state.
    pub fn with_state(mut self, new_app_state: AppState) -> Self {
        self.new_app_state = Some(new_app_state);
        self
    }
}

/// Options for reading app logs.
#[derive(Debug, Clone)]
pub struct AppLogsOptions {
    pub timeout_secs: f32,
    pub last_entry_id: Option<String>,
    pub file_descriptor: Option<FileDescriptor>,
    pub function_id: Option<String>,
    pub parametrized_function_id: Option<String>,
    pub input_id: Option<String>,
    pub task_id: Option<String>,
    pub function_call_id: Option<String>,
    pub sandbox_id: Option<String>,
}

impl Default for AppLogsOptions {
    fn default() -> Self {
        Self {
            timeout_secs: 2.0,
            last_entry_id: None,
            file_descriptor: None,
            function_id: None,
            parametrized_function_id: None,
            input_id: None,
            task_id: None,
            function_call_id: None,
            sandbox_id: None,
        }
    }
}

/// Single log line from app logs.
#[derive(Debug, Clone)]
pub struct AppLogEntry {
    pub message: String,
    pub timestamp: f64,
    pub timestamp_ns: Option<u64>,
    pub file_descriptor: FileDescriptor,
}

/// Batch of log entries returned by AppGetLogs.
#[derive(Debug, Clone)]
pub struct AppLogsBatch {
    pub entries: Vec<AppLogEntry>,
    pub entry_id: Option<String>,
    pub eof: bool,
    pub app_done: bool,
    pub task_id: Option<String>,
    pub function_id: Option<String>,
    pub input_id: Option<String>,
    pub image_id: Option<String>,
    pub pty_exec_id: Option<String>,
    pub root_function_id: Option<String>,
    pub ttl_days: Option<u32>,
}

/// Streaming logs reader for app logs.
pub struct AppLogsStream {
    inner: Streaming<TaskLogsBatch>,
}

impl AppLogsStream {
    pub async fn next_batch(&mut self) -> Result<Option<AppLogsBatch>> {
        let Some(batch) = self.inner.message().await? else {
            return Ok(None);
        };

        let entries = batch
            .items
            .into_iter()
            .map(|item| {
                let file_descriptor = FileDescriptor::try_from(item.file_descriptor)
                    .unwrap_or(FileDescriptor::Unspecified);
                AppLogEntry {
                    message: item.data,
                    timestamp: item.timestamp,
                    timestamp_ns: if item.timestamp_ns == 0 {
                        None
                    } else {
                        Some(item.timestamp_ns)
                    },
                    file_descriptor,
                }
            })
            .collect();

        Ok(Some(AppLogsBatch {
            entries,
            entry_id: optional_string(batch.entry_id),
            eof: batch.eof,
            app_done: batch.app_done,
            task_id: optional_string(batch.task_id),
            function_id: optional_string(batch.function_id),
            input_id: optional_string(batch.input_id),
            image_id: optional_string(batch.image_id),
            pty_exec_id: optional_string(batch.pty_exec_id),
            root_function_id: optional_string(batch.root_function_id),
            ttl_days: if batch.ttl_days == 0 {
                None
            } else {
                Some(batch.ttl_days)
            },
        }))
    }
}

/// Streaming helper that follows app logs until EOF (or until follow is disabled).
pub struct AppLogsFollower<'a> {
    client: &'a mut ModalClient,
    app: App,
    options: AppLogsOptions,
    follow: bool,
    last_entry_id: Option<String>,
    reached_eof: bool,
    stream: Option<AppLogsStream>,
}

impl<'a> AppLogsFollower<'a> {
    fn new(client: &'a mut ModalClient, app: &App, options: AppLogsOptions, follow: bool) -> Self {
        Self {
            client,
            app: app.clone(),
            last_entry_id: options.last_entry_id.clone(),
            options,
            follow,
            reached_eof: false,
            stream: None,
        }
    }

    pub async fn next_batch(&mut self) -> Result<Option<AppLogsBatch>> {
        if self.reached_eof || (!self.follow && self.stream.is_none()) {
            return Ok(None);
        }

        loop {
            if self.stream.is_none() {
                let mut options = self.options.clone();
                options.last_entry_id = self.last_entry_id.clone();
                self.stream = Some(app_logs_inner(self.client, &self.app, options).await?);
            }

            if let Some(batch) = self.stream.as_mut().unwrap().next_batch().await? {
                if let Some(entry_id) = &batch.entry_id {
                    self.last_entry_id = Some(entry_id.clone());
                }
                if batch.eof {
                    self.reached_eof = true;
                }
                return Ok(Some(batch));
            }

            self.stream = None;

            if self.reached_eof || !self.follow {
                return Ok(None);
            }

            sleep(Duration::from_millis(250)).await;
        }
    }
}

/// Namespaced app operations for ModalClient.
pub struct AppService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> AppService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
    }

    /// Get or create an app with the given name and environment.
    pub async fn from_name(
        &mut self,
        name: &str,
        environment: &str,
        options: AppOptions,
    ) -> Result<App> {
        let creation_type = if options.create_if_missing {
            ObjectCreationType::CreateIfMissing
        } else {
            ObjectCreationType::Unspecified
        };

        let response = self
            .client
            .inner_mut()
            .app_get_or_create(AppGetOrCreateRequest {
                app_name: name.to_string(),
                environment_name: environment.to_string(),
                object_creation_type: creation_type as i32,
            })
            .await?;

        let app_id = response.into_inner().app_id;
        Ok(App::new(app_id, name, environment))
    }

    /// Create a new app with the given options.
    pub async fn create(
        &mut self,
        environment: &str,
        options: AppCreateOptions,
    ) -> Result<AppCreateResult> {
        let response = self
            .client
            .inner_mut()
            .app_create(AppCreateRequest {
                client_id: String::new(),
                description: options.description.unwrap_or_default(),
                environment_name: environment.to_string(),
                app_state: options.app_state as i32,
                tags: options.tags,
            })
            .await?
            .into_inner();

        let app = App::new(response.app_id, String::new(), environment);
        Ok(AppCreateResult {
            app,
            app_page_url: response.app_page_url,
            app_logs_url: response.app_logs_url,
        })
    }

    /// List apps in an environment.
    pub async fn list(
        &mut self,
        environment: &str,
        _options: AppListOptions,
    ) -> Result<Vec<AppInfo>> {
        let response = self
            .client
            .inner_mut()
            .app_list(app_list_request(environment))
            .await?
            .into_inner();

        Ok(response
            .apps
            .iter()
            .map(|item| app_info_from_item(item, environment))
            .collect())
    }

    /// Deploy an app under a name.
    pub async fn deploy(
        &mut self,
        app: &App,
        options: AppDeployOptions,
    ) -> Result<AppDeployResult> {
        let response = self
            .client
            .inner_mut()
            .app_deploy(app_deploy_request(app, options)?)
            .await?
            .into_inner();

        Ok(app_deploy_result_from_response(response))
    }

    /// Read deployment history for an app.
    pub async fn deployment_history(&mut self, app: &App) -> Result<Vec<AppDeploymentInfo>> {
        let response = self
            .client
            .inner_mut()
            .app_deployment_history(AppDeploymentHistoryRequest {
                app_id: app.id.clone(),
            })
            .await?
            .into_inner();

        Ok(response
            .app_deployment_histories
            .iter()
            .map(app_deployment_info_from_proto)
            .collect())
    }

    /// Load app layout metadata.
    pub async fn layout(&mut self, app: &App) -> Result<AppLayoutInfo> {
        let response = self
            .client
            .inner_mut()
            .app_get_layout(AppGetLayoutRequest {
                app_id: app.id.clone(),
            })
            .await?
            .into_inner();

        Ok(app_layout_from_proto(response.app_layout.as_ref()))
    }

    /// Load app object metadata.
    pub async fn get_objects(
        &mut self,
        app: &App,
        options: AppGetObjectsOptions,
    ) -> Result<Vec<AppObjectInfo>> {
        let response = self
            .client
            .inner_mut()
            .app_get_objects(app_get_objects_request(app, options))
            .await?
            .into_inner();

        Ok(response
            .items
            .iter()
            .map(app_object_info_from_item)
            .collect())
    }

    /// Read app tags.
    pub async fn get_tags(&mut self, app: &App) -> Result<HashMap<String, String>> {
        let response = self
            .client
            .inner_mut()
            .app_get_tags(AppGetTagsRequest {
                app_id: app.id.clone(),
            })
            .await?
            .into_inner();

        Ok(response.tags)
    }

    /// Publish an app under a deployment name.
    pub async fn publish(
        &mut self,
        app: &App,
        options: AppPublishOptions,
    ) -> Result<AppPublishResult> {
        let response = self
            .client
            .inner_mut()
            .app_publish(app_publish_request(app, options)?)
            .await?
            .into_inner();

        Ok(app_publish_result_from_response(response))
    }

    /// Roll back an app deployment version.
    pub async fn rollback(&mut self, app: &App, version: i32) -> Result<()> {
        self.client
            .inner_mut()
            .app_rollback(AppRollbackRequest {
                app_id: app.id.clone(),
                version,
            })
            .await?;
        Ok(())
    }

    /// Replace indexed and unindexed object IDs for an app.
    pub async fn set_objects(&mut self, app: &App, options: AppSetObjectsOptions) -> Result<()> {
        self.client
            .inner_mut()
            .app_set_objects(app_set_objects_request(app, options))
            .await?;
        Ok(())
    }

    /// Replace app tags.
    pub async fn set_tags(&mut self, app: &App, tags: HashMap<String, String>) -> Result<()> {
        self.client
            .inner_mut()
            .app_set_tags(AppSetTagsRequest {
                app_id: app.id.clone(),
                tags,
            })
            .await?;
        Ok(())
    }

    /// Stop an app.
    pub async fn stop(&mut self, app: &App, source: AppStopSource) -> Result<()> {
        self.client
            .inner_mut()
            .app_stop(AppStopRequest {
                app_id: app.id.clone(),
                source: source as i32,
            })
            .await?;
        Ok(())
    }

    /// Stream app logs.
    pub async fn logs(&mut self, app: &App, options: AppLogsOptions) -> Result<AppLogsStream> {
        app_logs_inner(self.client, app, options).await
    }

    /// Create a log follower that fetches app logs until EOF (or until follow is disabled).
    pub fn logs_follow(
        &mut self,
        app: &App,
        options: AppLogsOptions,
        follow: bool,
    ) -> AppLogsFollower<'_> {
        AppLogsFollower::new(self.client, app, options, follow)
    }
}

async fn app_logs_inner(
    client: &mut ModalClient,
    app: &App,
    options: AppLogsOptions,
) -> Result<AppLogsStream> {
    let request = AppGetLogsRequest {
        app_id: app.id.clone(),
        timeout: options.timeout_secs,
        last_entry_id: options.last_entry_id.unwrap_or_default(),
        file_descriptor: options
            .file_descriptor
            .unwrap_or(FileDescriptor::Unspecified) as i32,
        function_id: options.function_id.unwrap_or_default(),
        parametrized_function_id: options.parametrized_function_id.unwrap_or_default(),
        input_id: options.input_id.unwrap_or_default(),
        task_id: options.task_id.unwrap_or_default(),
        function_call_id: options.function_call_id.unwrap_or_default(),
        sandbox_id: options.sandbox_id.unwrap_or_default(),
    };

    let stream = client.inner_mut().app_get_logs(request).await?.into_inner();
    Ok(AppLogsStream { inner: stream })
}

fn app_list_request(environment: &str) -> AppListRequest {
    AppListRequest {
        environment_name: environment.to_string(),
    }
}

fn app_info_from_item(item: &app_list_response::AppListItem, environment: &str) -> AppInfo {
    AppInfo {
        id: item.app_id.clone(),
        name: item.name.clone(),
        environment: environment.to_string(),
        description: optional_string(item.description.clone()),
        state: AppState::try_from(item.state).unwrap_or(AppState::Unspecified),
        created_at: optional_positive(item.created_at),
        stopped_at: optional_positive(item.stopped_at),
        running_tasks: item.n_running_tasks,
    }
}

fn app_deploy_request(app: &App, options: AppDeployOptions) -> Result<AppDeployRequest> {
    Ok(AppDeployRequest {
        app_id: app.id.clone(),
        name: required_string("deployment name", options.name)?,
        object_entity: options.object_entity.unwrap_or_default(),
        visibility: options.visibility as i32,
        tag: options.tag.unwrap_or_default(),
    })
}

fn app_deploy_result_from_response(response: AppDeployResponse) -> AppDeployResult {
    AppDeployResult { url: response.url }
}

fn app_publish_request(app: &App, options: AppPublishOptions) -> Result<AppPublishRequest> {
    Ok(AppPublishRequest {
        app_id: app.id.clone(),
        name: required_string("deployment name", options.name)?,
        deployment_tag: options.deployment_tag.unwrap_or_default(),
        app_state: options.app_state as i32,
        function_ids: options.function_ids,
        class_ids: options.class_ids,
        definition_ids: options.definition_ids,
        rollback_version: options.rollback_version.unwrap_or_default(),
        client_version: String::new(),
        commit_info: options.commit_info.map(commit_info_to_proto),
        tags: options.tags,
    })
}

fn app_publish_result_from_response(response: AppPublishResponse) -> AppPublishResult {
    AppPublishResult {
        url: response.url,
        warnings: response
            .server_warnings
            .iter()
            .map(app_publish_warning_from_proto)
            .collect(),
    }
}

fn app_deployment_info_from_proto(history: &AppDeploymentHistory) -> AppDeploymentInfo {
    AppDeploymentInfo {
        app_id: history.app_id.clone(),
        version: history.version,
        client_version: optional_string(history.client_version.clone()),
        deployed_at: optional_positive(history.deployed_at),
        deployed_by: optional_string(history.deployed_by.clone()),
        deployed_by_avatar_url: optional_string(history.deployed_by_avatar_url.clone()),
        tag: optional_string(history.tag.clone()),
        rollback_version: if history.rollback_version == 0 {
            None
        } else {
            Some(history.rollback_version)
        },
        rollback_allowed: history.rollback_allowed,
        commit_info: history.commit_info.as_ref().map(commit_info_from_proto),
    }
}

fn app_layout_from_proto(layout: Option<&crate::api::AppLayout>) -> AppLayoutInfo {
    let Some(layout) = layout else {
        return AppLayoutInfo::default();
    };

    AppLayoutInfo {
        object_ids: layout
            .objects
            .iter()
            .map(|object| object.object_id.clone())
            .collect(),
        function_ids: layout.function_ids.clone(),
        class_ids: layout.class_ids.clone(),
    }
}

fn app_get_objects_request(app: &App, options: AppGetObjectsOptions) -> AppGetObjectsRequest {
    AppGetObjectsRequest {
        app_id: app.id.clone(),
        include_unindexed: options.include_unindexed,
        only_class_function: options.only_class_function,
    }
}

fn app_object_info_from_item(item: &AppGetObjectsItem) -> AppObjectInfo {
    let (object_id, kind) = item
        .object
        .as_ref()
        .map(|object| {
            (
                object.object_id.clone(),
                app_object_kind_from_proto(object.handle_metadata_oneof.as_ref()),
            )
        })
        .unwrap_or_else(|| (String::new(), AppObjectKind::Unknown));

    AppObjectInfo {
        tag: optional_string(item.tag.clone()),
        object_id,
        kind,
    }
}

fn app_object_kind_from_proto(
    handle_metadata: Option<&object::HandleMetadataOneof>,
) -> AppObjectKind {
    match handle_metadata {
        Some(object::HandleMetadataOneof::FunctionHandleMetadata(_)) => AppObjectKind::Function,
        Some(object::HandleMetadataOneof::MountHandleMetadata(_)) => AppObjectKind::Mount,
        Some(object::HandleMetadataOneof::ClassHandleMetadata(_)) => AppObjectKind::Class,
        Some(object::HandleMetadataOneof::SandboxHandleMetadata(_)) => AppObjectKind::Sandbox,
        Some(object::HandleMetadataOneof::VolumeMetadata(_)) => AppObjectKind::Volume,
        None => AppObjectKind::Unknown,
    }
}

fn app_set_objects_request(app: &App, options: AppSetObjectsOptions) -> AppSetObjectsRequest {
    AppSetObjectsRequest {
        app_id: app.id.clone(),
        indexed_object_ids: options.indexed_object_ids,
        client_id: String::new(),
        unindexed_object_ids: options.unindexed_object_ids,
        new_app_state: options.new_app_state.unwrap_or(AppState::Unspecified) as i32,
    }
}

fn commit_info_to_proto(commit_info: AppCommitInfo) -> CommitInfo {
    CommitInfo {
        vcs: commit_info.vcs.unwrap_or_default(),
        branch: commit_info.branch.unwrap_or_default(),
        commit_hash: commit_info.commit_hash.unwrap_or_default(),
        commit_timestamp: commit_info.commit_timestamp.unwrap_or_default(),
        dirty: commit_info.dirty,
        author_name: commit_info.author_name.unwrap_or_default(),
        author_email: commit_info.author_email.unwrap_or_default(),
        repo_url: commit_info.repo_url.unwrap_or_default(),
    }
}

fn commit_info_from_proto(commit_info: &CommitInfo) -> AppCommitInfo {
    AppCommitInfo {
        vcs: optional_string(commit_info.vcs.clone()),
        branch: optional_string(commit_info.branch.clone()),
        commit_hash: optional_string(commit_info.commit_hash.clone()),
        commit_timestamp: if commit_info.commit_timestamp == 0 {
            None
        } else {
            Some(commit_info.commit_timestamp)
        },
        dirty: commit_info.dirty,
        author_name: optional_string(commit_info.author_name.clone()),
        author_email: optional_string(commit_info.author_email.clone()),
        repo_url: optional_string(commit_info.repo_url.clone()),
    }
}

fn app_publish_warning_from_proto(warning: &Warning) -> AppPublishWarning {
    AppPublishWarning {
        warning_type: app_publish_warning_type_from_i32(warning.r#type),
        message: warning.message.clone(),
    }
}

fn app_publish_warning_type_from_i32(value: i32) -> AppPublishWarningType {
    match value {
        0 => AppPublishWarningType::Unspecified,
        1 => AppPublishWarningType::ClientDeprecation,
        2 => AppPublishWarningType::ResourceLimit,
        3 => AppPublishWarningType::FunctionConfiguration,
        other => AppPublishWarningType::Unknown(other),
    }
}

fn required_string(label: &str, value: String) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        Err(Error::Invalid(format!("{label} cannot be empty")))
    } else {
        Ok(trimmed.to_string())
    }
}

fn optional_string(value: String) -> Option<String> {
    if value.is_empty() { None } else { Some(value) }
}

fn optional_positive(value: f64) -> Option<f64> {
    if value > 0.0 { Some(value) } else { None }
}

#[cfg(test)]
mod tests {
    use super::{
        AppCommitInfo, AppDeployOptions, AppGetObjectsOptions, AppLayoutInfo, AppObjectKind,
        AppPublishOptions, AppPublishWarningType, AppSetObjectsOptions, app_deploy_request,
        app_deployment_info_from_proto, app_get_objects_request, app_info_from_item,
        app_layout_from_proto, app_object_info_from_item, app_publish_request,
        app_publish_result_from_response, app_set_objects_request,
    };
    use crate::api::{
        AppDeployVisibility, AppDeploymentHistory, AppGetObjectsItem, AppLayout,
        AppPublishResponse, AppState, CommitInfo, FunctionHandleMetadata, Object, Warning,
        app_list_response, object,
    };
    use std::collections::HashMap;

    #[test]
    fn app_info_maps_optional_fields() {
        let item = app_list_response::AppListItem {
            app_id: "ap-123".to_string(),
            description: "".to_string(),
            state: AppState::Deployed as i32,
            created_at: 10.0,
            stopped_at: 0.0,
            n_running_tasks: 3,
            name: "demo".to_string(),
        };

        let info = app_info_from_item(&item, "main");
        assert_eq!(info.id, "ap-123");
        assert_eq!(info.name, "demo");
        assert_eq!(info.environment, "main");
        assert_eq!(info.description, None);
        assert_eq!(info.state, AppState::Deployed);
        assert_eq!(info.created_at, Some(10.0));
        assert_eq!(info.stopped_at, None);
        assert_eq!(info.running_tasks, 3);
    }

    #[test]
    fn deploy_request_trims_name_and_maps_fields() {
        let app = crate::app::App::new("ap-123", "demo", "main");
        let request = app_deploy_request(
            &app,
            AppDeployOptions::default()
                .with_name(" demo-deploy ")
                .with_object_entity("entity")
                .with_visibility(AppDeployVisibility::Public)
                .with_tag("stable"),
        )
        .unwrap();

        assert_eq!(request.app_id, "ap-123");
        assert_eq!(request.name, "demo-deploy");
        assert_eq!(request.object_entity, "entity");
        assert_eq!(request.visibility, AppDeployVisibility::Public as i32);
        assert_eq!(request.tag, "stable");
    }

    #[test]
    fn publish_request_maps_commit_info_and_tags() {
        let app = crate::app::App::new("ap-123", "demo", "main");
        let mut function_ids = HashMap::new();
        function_ids.insert("f".to_string(), "fu-1".to_string());
        let mut tags = HashMap::new();
        tags.insert("team".to_string(), "sdk".to_string());

        let request = app_publish_request(
            &app,
            AppPublishOptions::default()
                .with_name("deploy")
                .with_state(AppState::Deployed)
                .with_function_ids(function_ids.clone())
                .with_commit_info(
                    AppCommitInfo::default()
                        .with_vcs("git")
                        .with_branch("main")
                        .with_commit_hash("abc123")
                        .with_dirty(true),
                )
                .with_tags(tags.clone()),
        )
        .unwrap();

        assert_eq!(request.app_id, "ap-123");
        assert_eq!(request.name, "deploy");
        assert_eq!(request.app_state, AppState::Deployed as i32);
        assert_eq!(request.function_ids, function_ids);
        assert_eq!(request.tags, tags);
        assert_eq!(
            request.commit_info,
            Some(CommitInfo {
                vcs: "git".to_string(),
                branch: "main".to_string(),
                commit_hash: "abc123".to_string(),
                commit_timestamp: 0,
                dirty: true,
                author_name: "".to_string(),
                author_email: "".to_string(),
                repo_url: "".to_string(),
            })
        );
    }

    #[test]
    fn deployment_history_maps_optional_fields() {
        let info = app_deployment_info_from_proto(&AppDeploymentHistory {
            app_id: "ap-123".to_string(),
            version: 7,
            client_version: "".to_string(),
            deployed_at: 12.0,
            deployed_by: "tester".to_string(),
            deployed_by_avatar_url: "".to_string(),
            tag: "stable".to_string(),
            rollback_version: 0,
            rollback_allowed: true,
            commit_info: Some(CommitInfo {
                vcs: "git".to_string(),
                branch: "".to_string(),
                commit_hash: "abc".to_string(),
                commit_timestamp: 123,
                dirty: false,
                author_name: "".to_string(),
                author_email: "".to_string(),
                repo_url: "".to_string(),
            }),
        });

        assert_eq!(info.version, 7);
        assert_eq!(info.client_version, None);
        assert_eq!(info.deployed_at, Some(12.0));
        assert_eq!(info.deployed_by.as_deref(), Some("tester"));
        assert_eq!(info.deployed_by_avatar_url, None);
        assert_eq!(info.tag.as_deref(), Some("stable"));
        assert_eq!(info.rollback_version, None);
        assert!(info.rollback_allowed);
        assert_eq!(
            info.commit_info,
            Some(AppCommitInfo {
                vcs: Some("git".to_string()),
                branch: None,
                commit_hash: Some("abc".to_string()),
                commit_timestamp: Some(123),
                dirty: false,
                author_name: None,
                author_email: None,
                repo_url: None,
            })
        );
    }

    #[test]
    fn layout_maps_object_ids_and_lookup_maps() {
        let mut function_ids = HashMap::new();
        function_ids.insert("tag".to_string(), "fu-1".to_string());
        let layout = app_layout_from_proto(Some(&AppLayout {
            objects: vec![Object {
                object_id: "ob-1".to_string(),
                handle_metadata_oneof: None,
            }],
            function_ids: function_ids.clone(),
            class_ids: HashMap::new(),
        }));

        assert_eq!(
            layout,
            AppLayoutInfo {
                object_ids: vec!["ob-1".to_string()],
                function_ids,
                class_ids: HashMap::new(),
            }
        );
    }

    #[test]
    fn get_objects_request_defaults_to_class_function_filter() {
        let app = crate::app::App::new("ap-123", "demo", "main");
        let request = app_get_objects_request(&app, AppGetObjectsOptions::default());
        assert_eq!(request.app_id, "ap-123");
        assert!(!request.include_unindexed);
        assert!(request.only_class_function);
    }

    #[test]
    fn object_info_detects_kind_and_optional_tag() {
        let info = app_object_info_from_item(&AppGetObjectsItem {
            tag: "".to_string(),
            object: Some(Object {
                object_id: "ob-1".to_string(),
                handle_metadata_oneof: Some(object::HandleMetadataOneof::FunctionHandleMetadata(
                    FunctionHandleMetadata::default(),
                )),
            }),
        });

        assert_eq!(info.tag, None);
        assert_eq!(info.object_id, "ob-1");
        assert_eq!(info.kind, AppObjectKind::Function);
    }

    #[test]
    fn set_objects_request_uses_unspecified_state_when_absent() {
        let app = crate::app::App::new("ap-123", "demo", "main");
        let request = app_set_objects_request(
            &app,
            AppSetObjectsOptions::default().with_unindexed_object_ids(vec!["ob-1".to_string()]),
        );

        assert_eq!(request.app_id, "ap-123");
        assert_eq!(request.unindexed_object_ids, vec!["ob-1".to_string()]);
        assert_eq!(request.new_app_state, AppState::Unspecified as i32);
    }

    #[test]
    fn publish_result_maps_warning_types() {
        let result = app_publish_result_from_response(AppPublishResponse {
            url: "https://modal.test".to_string(),
            server_warnings: vec![Warning {
                r#type: 2,
                message: "limit".to_string(),
            }],
        });

        assert_eq!(result.url, "https://modal.test");
        assert_eq!(result.warnings.len(), 1);
        assert_eq!(
            result.warnings[0].warning_type,
            AppPublishWarningType::ResourceLimit
        );
        assert_eq!(result.warnings[0].message, "limit");
    }
}
