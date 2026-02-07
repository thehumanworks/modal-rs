//! Modal App abstraction.

use std::collections::HashMap;

use crate::api::{
    AppCreateRequest, AppGetLogsRequest, AppGetOrCreateRequest, AppState, FileDescriptor,
    ObjectCreationType, TaskLogsBatch,
};
use crate::client::{AppOptions, ModalClient};
use crate::error::Result;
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
            entry_id: if batch.entry_id.is_empty() {
                None
            } else {
                Some(batch.entry_id)
            },
            eof: batch.eof,
            app_done: batch.app_done,
            task_id: if batch.task_id.is_empty() {
                None
            } else {
                Some(batch.task_id)
            },
            function_id: if batch.function_id.is_empty() {
                None
            } else {
                Some(batch.function_id)
            },
            input_id: if batch.input_id.is_empty() {
                None
            } else {
                Some(batch.input_id)
            },
            image_id: if batch.image_id.is_empty() {
                None
            } else {
                Some(batch.image_id)
            },
            pty_exec_id: if batch.pty_exec_id.is_empty() {
                None
            } else {
                Some(batch.pty_exec_id)
            },
            root_function_id: if batch.root_function_id.is_empty() {
                None
            } else {
                Some(batch.root_function_id)
            },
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
