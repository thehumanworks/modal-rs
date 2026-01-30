//! Modal App abstraction.

use std::collections::HashMap;

use crate::api::{AppCreateRequest, AppGetOrCreateRequest, AppState, ObjectCreationType};
use crate::client::{AppOptions, ModalClient};
use crate::error::Result;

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
}
