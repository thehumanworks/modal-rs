//! High-level Modal client with built-in authentication.

use tonic::codegen::InterceptedService;
use tonic::metadata::MetadataValue;
use tonic::transport::{Channel, ClientTlsConfig};
use tonic::{Request, Status};

use crate::api::modal_client_client::ModalClientClient;
use crate::api::{AppGetOrCreateRequest, ObjectCreationType};
use crate::app::{App, AppService};
use crate::auth::AuthService;
use crate::cloud_bucket_mount::CloudBucketMount;
use crate::cls::ClsService;
use crate::cluster::ClusterService;
use crate::container::ContainerService;
use crate::dict::DictService;
use crate::domain::DomainService;
use crate::environment::EnvironmentService;
use crate::error::Result;
use crate::function::FunctionService;
use crate::image::ImageService;
use crate::mount::MountService;
use crate::network_file_system::NetworkFileSystemService;
use crate::proxy::ProxyService;
use crate::queue::QueueService;
use crate::secret::SecretService;
use crate::tunnel::TunnelService;
use crate::utils::config::{ModalConfig, read_modal_config};
use crate::volume::VolumeService;
use crate::workspace::WorkspaceService;
const CLIENT_VERSION: &str = "1.3.1";

/// Options for getting or creating an app.
#[derive(Debug, Clone, Default)]
pub struct AppOptions {
    /// If true, create the app if it doesn't exist. Defaults to false.
    pub create_if_missing: bool,
}

impl AppOptions {
    /// Create options with `create_if_missing` set to true.
    pub fn create_if_missing() -> Self {
        Self {
            create_if_missing: true,
        }
    }
}

/// Authentication interceptor that adds Modal credentials to each request.
#[derive(Clone)]
pub struct AuthInterceptor {
    token_id: MetadataValue<tonic::metadata::Ascii>,
    token_secret: MetadataValue<tonic::metadata::Ascii>,
    client_version: MetadataValue<tonic::metadata::Ascii>,
}

impl tonic::service::Interceptor for AuthInterceptor {
    fn call(&mut self, mut request: Request<()>) -> std::result::Result<Request<()>, Status> {
        request
            .metadata_mut()
            .insert("x-modal-token-id", self.token_id.clone());
        request
            .metadata_mut()
            .insert("x-modal-token-secret", self.token_secret.clone());
        request
            .metadata_mut()
            .insert("x-modal-client-version", self.client_version.clone());
        Ok(request)
    }
}

/// High-level client for interacting with the Modal API.
///
/// This client handles TLS configuration and authentication automatically.
///
/// # Example
///
/// ```rust,no_run
/// use modal_rs::{AppOptions, ModalClient};
///
/// #[tokio::main]
/// async fn main() -> Result<(), Box<dyn std::error::Error>> {
///     let mut client = ModalClient::connect().await?;
///     let app = client
///         .get_or_create_app("my-app", "main", AppOptions::create_if_missing())
///         .await?;
///     println!("App ID: {}", app.id);
///     Ok(())
/// }
/// ```
#[derive(Debug, Clone)]
pub struct ModalClient {
    inner: ModalClientClient<InterceptedService<Channel, AuthInterceptor>>,
    config: ModalConfig,
}

impl ModalClient {
    /// Connect to Modal API using config resolved from `~/.modal.toml`.
    ///
    /// Config resolution follows the libmodal-go / libmodal-js precedence rules:
    /// - `MODAL_CONFIG_PATH` overrides the config file path
    /// - `MODAL_PROFILE` selects a profile, otherwise the first profile with `active = true`
    /// - env vars (e.g. `MODAL_TOKEN_ID`, `MODAL_TOKEN_SECRET`, `MODAL_SERVER_URL`) override
    ///   profile values
    pub async fn connect() -> Result<Self> {
        let config = read_modal_config()?;
        Self::from_config(config).await
    }

    /// Connect to Modal API using explicit credentials.
    ///
    /// This is useful for scenarios where credentials are provided at runtime
    /// (e.g., web UI authentication) rather than from config files.
    pub async fn connect_with_credentials(token_id: &str, token_secret: &str) -> Result<Self> {
        let config = ModalConfig {
            profile: "runtime".to_string(),
            server_url: "https://api.modal.com".to_string(),
            token_id: token_id.to_string(),
            token_secret: token_secret.to_string(),
            environment: None,
            image_builder_version: None,
            loglevel: None,
            task_command_router_insecure: false,
        };
        Self::from_config(config).await
    }

    /// Connect to Modal API using the provided configuration.
    pub async fn from_config(config: ModalConfig) -> Result<Self> {
        // Configure TLS
        let tls = ClientTlsConfig::new().with_native_roots();

        // Normalize the server URL (ensure a scheme).
        let mut config = config;
        config.server_url = normalize_server_url(&config.server_url);

        // Connect to Modal API.
        let mut endpoint = Channel::from_shared(config.server_url.clone()).map_err(|err| {
            crate::error::Error::Invalid(format!("invalid Modal server url: {}", err))
        })?;
        if config.server_url.starts_with("https://") {
            endpoint = endpoint.tls_config(tls)?;
        }
        let channel = endpoint.connect().await?;

        // Create auth interceptor
        let interceptor = AuthInterceptor {
            token_id: config.token_id.parse()?,
            token_secret: config.token_secret.parse()?,
            client_version: CLIENT_VERSION.parse()?,
        };

        let inner = ModalClientClient::with_interceptor(channel, interceptor);

        Ok(Self { inner, config })
    }

    /// Get or create an app with the given name and environment.
    ///
    /// Use `AppOptions::create_if_missing()` to create the app if it doesn't exist.
    pub async fn get_or_create_app(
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
            .inner
            .app_get_or_create(AppGetOrCreateRequest {
                app_name: name.to_string(),
                environment_name: environment.to_string(),
                object_creation_type: creation_type as i32,
            })
            .await?;

        let app_id = response.into_inner().app_id;

        Ok(App::new(app_id, name, environment))
    }

    /// Access app operations via a namespaced service.
    pub fn apps(&mut self) -> AppService<'_> {
        AppService::new(self)
    }

    /// Access auth and token-flow operations via a namespaced service.
    pub fn auth(&mut self) -> AuthService<'_> {
        AuthService::new(self)
    }

    /// Access app operations via a namespaced service (alias of `apps`).
    pub fn app(&mut self) -> AppService<'_> {
        AppService::new(self)
    }

    /// Access domain operations via a namespaced service.
    pub fn domains(&mut self) -> DomainService<'_> {
        DomainService::new(self)
    }

    /// Access domain operations via a namespaced service (alias of `domains`).
    pub fn domain(&mut self) -> DomainService<'_> {
        DomainService::new(self)
    }

    /// Access image operations via a namespaced service.
    pub fn images(&mut self) -> ImageService<'_> {
        ImageService::new(self)
    }

    /// Access image operations via a namespaced service (alias of `images`).
    pub fn image(&mut self) -> ImageService<'_> {
        ImageService::new(self)
    }

    /// Construct a typed cloud bucket mount configuration.
    pub fn cloud_bucket_mount(&self, bucket_name: impl Into<String>) -> CloudBucketMount {
        CloudBucketMount::new(bucket_name)
    }

    /// Access mount operations via a namespaced service.
    pub fn mounts(&mut self) -> MountService<'_> {
        MountService::new(self)
    }

    /// Access mount operations via a namespaced service (alias of `mounts`).
    pub fn mount(&mut self) -> MountService<'_> {
        MountService::new(self)
    }

    /// Access network file system operations via a namespaced service.
    pub fn network_file_systems(&mut self) -> NetworkFileSystemService<'_> {
        NetworkFileSystemService::new(self)
    }

    /// Access network file system operations via a namespaced service (alias of `network_file_systems`).
    pub fn network_file_system(&mut self) -> NetworkFileSystemService<'_> {
        NetworkFileSystemService::new(self)
    }

    /// Access secret operations via a namespaced service.
    pub fn secrets(&mut self) -> SecretService<'_> {
        SecretService::new(self)
    }

    /// Access secret operations via a namespaced service (alias of `secrets`).
    pub fn secret(&mut self) -> SecretService<'_> {
        SecretService::new(self)
    }

    /// Access dict operations via a namespaced service.
    pub fn dicts(&mut self) -> DictService<'_> {
        DictService::new(self)
    }

    /// Access dict operations via a namespaced service (alias of `dicts`).
    pub fn dict(&mut self) -> DictService<'_> {
        DictService::new(self)
    }

    /// Access queue operations via a namespaced service.
    pub fn queues(&mut self) -> QueueService<'_> {
        QueueService::new(self)
    }

    /// Access queue operations via a namespaced service (alias of `queues`).
    pub fn queue(&mut self) -> QueueService<'_> {
        QueueService::new(self)
    }

    /// Access proxy lookup operations via a namespaced service.
    pub fn proxies(&mut self) -> ProxyService<'_> {
        ProxyService::new(self)
    }

    /// Access proxy lookup operations via a namespaced service (alias of `proxies`).
    pub fn proxy(&mut self) -> ProxyService<'_> {
        ProxyService::new(self)
    }

    /// Access function operations via a namespaced service.
    pub fn functions(&mut self) -> FunctionService<'_> {
        FunctionService::new(self)
    }

    /// Access function operations via a namespaced service (alias of `functions`).
    pub fn function(&mut self) -> FunctionService<'_> {
        FunctionService::new(self)
    }

    /// Access deployed class operations via a namespaced service.
    pub fn classes(&mut self) -> ClsService<'_> {
        ClsService::new(self)
    }

    /// Access deployed class operations via a namespaced service (alias of `classes`).
    pub fn cls(&mut self) -> ClsService<'_> {
        ClsService::new(self)
    }

    /// Access container/task operations via a namespaced service.
    pub fn containers(&mut self) -> ContainerService<'_> {
        ContainerService::new(self)
    }

    /// Access container/task operations via a namespaced service (alias of `containers`).
    pub fn container(&mut self) -> ContainerService<'_> {
        ContainerService::new(self)
    }

    /// Access cluster inspection operations via a namespaced service.
    pub fn clusters(&mut self) -> ClusterService<'_> {
        ClusterService::new(self)
    }

    /// Access cluster inspection operations via a namespaced service (alias of `clusters`).
    pub fn cluster(&mut self) -> ClusterService<'_> {
        ClusterService::new(self)
    }

    /// Access environment operations via a namespaced service.
    pub fn environments(&mut self) -> EnvironmentService<'_> {
        EnvironmentService::new(self)
    }

    /// Access explicit tunnel operations via a namespaced service.
    pub fn tunnels(&mut self) -> TunnelService<'_> {
        TunnelService::new(self)
    }

    /// Access explicit tunnel operations via a namespaced service (alias of `tunnels`).
    pub fn tunnel(&mut self) -> TunnelService<'_> {
        TunnelService::new(self)
    }

    /// Access volume operations via a namespaced service.
    pub fn volumes(&mut self) -> VolumeService<'_> {
        VolumeService::new(self)
    }

    /// Access volume operations via a namespaced service (alias of `volumes`).
    pub fn volume(&mut self) -> VolumeService<'_> {
        VolumeService::new(self)
    }

    /// Access workspace utility operations via a namespaced service.
    pub fn workspaces(&mut self) -> WorkspaceService<'_> {
        WorkspaceService::new(self)
    }

    /// Access workspace utility operations via a namespaced service (alias of `workspaces`).
    pub fn workspace(&mut self) -> WorkspaceService<'_> {
        WorkspaceService::new(self)
    }

    /// Resolve the image builder version to use.
    pub fn image_builder_version(&self) -> String {
        self.config
            .image_builder_version
            .clone()
            .unwrap_or_else(|| "2024.10".to_string())
    }

    /// Whether the task command router should be connected to without TLS.
    ///
    /// This mirrors libmodal-js `task_command_router_insecure` behavior.
    pub fn task_command_router_insecure(&self) -> bool {
        self.config.task_command_router_insecure
    }

    /// Get the default environment from the resolved config, if set.
    pub fn environment(&self) -> Option<&str> {
        self.config.environment.as_deref()
    }

    /// Get the underlying gRPC client for low-level operations.
    ///
    /// Use this when you need access to gRPC methods not wrapped by this client.
    pub fn inner_mut(
        &mut self,
    ) -> &mut ModalClientClient<InterceptedService<Channel, AuthInterceptor>> {
        &mut self.inner
    }
}

fn normalize_server_url(url: &str) -> String {
    if url.starts_with("http://") || url.starts_with("https://") {
        url.to_string()
    } else {
        format!("https://{}", url)
    }
}
