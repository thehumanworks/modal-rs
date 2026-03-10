//! Typed function/class authoring payloads for FunctionPrecreate/FunctionCreate/ClassCreate.
//!
//! This module keeps generated protobuf request/response types internal while exposing
//! Rust-native builders for authoring operations.

use std::collections::{BTreeMap, HashMap};

use crate::api;
use crate::authoring::{Retries, Schedule, SchedulerPlacement};
use crate::cloud_bucket_mount::CloudBucketMount;
use crate::error::{Error, Result};

/// Public function kind used by function authoring helpers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FunctionKind {
    #[default]
    Function,
    Generator,
}

impl FunctionKind {
    pub(crate) fn as_proto(self) -> i32 {
        match self {
            Self::Function => api::function::FunctionType::Function as i32,
            Self::Generator => api::function::FunctionType::Generator as i32,
        }
    }
}

/// Definition payload type for function source code.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FunctionDefinitionType {
    #[default]
    Serialized,
    File,
}

impl FunctionDefinitionType {
    pub(crate) fn as_proto(self) -> i32 {
        match self {
            Self::Serialized => api::function::DefinitionType::Serialized as i32,
            Self::File => api::function::DefinitionType::File as i32,
        }
    }
}

/// Function input/output wire format preference for authored functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FunctionDataFormat {
    Pickle,
    Cbor,
}

impl FunctionDataFormat {
    pub(crate) fn as_proto(self) -> i32 {
        match self {
            Self::Pickle => api::DataFormat::Pickle as i32,
            Self::Cbor => api::DataFormat::Cbor as i32,
        }
    }
}

impl TryFrom<i32> for FunctionDataFormat {
    type Error = Error;

    fn try_from(value: i32) -> Result<Self> {
        match api::DataFormat::try_from(value).unwrap_or(api::DataFormat::Unspecified) {
            api::DataFormat::Pickle => Ok(Self::Pickle),
            api::DataFormat::Cbor => Ok(Self::Cbor),
            other => Err(Error::Invalid(format!(
                "unsupported data format for function authoring metadata: {:?}",
                other
            ))),
        }
    }
}

/// Supported webhook type for function authoring.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FunctionWebhookType {
    #[default]
    Function,
    AsgiApp,
    WsgiApp,
    WebServer,
}

impl FunctionWebhookType {
    fn as_proto(self) -> i32 {
        match self {
            Self::Function => api::WebhookType::Function as i32,
            Self::AsgiApp => api::WebhookType::AsgiApp as i32,
            Self::WsgiApp => api::WebhookType::WsgiApp as i32,
            Self::WebServer => api::WebhookType::WebServer as i32,
        }
    }
}

/// Async webhook mode for function authoring.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FunctionWebhookAsyncMode {
    Disabled,
    Trigger,
    #[default]
    Auto,
}

impl FunctionWebhookAsyncMode {
    fn as_proto(self) -> i32 {
        match self {
            Self::Disabled => api::WebhookAsyncMode::Disabled as i32,
            Self::Trigger => api::WebhookAsyncMode::Trigger as i32,
            Self::Auto => api::WebhookAsyncMode::Auto as i32,
        }
    }
}

/// Typed webhook configuration used by precreate/create helpers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FunctionWebhook {
    webhook_type: FunctionWebhookType,
    method: Option<String>,
    requested_suffix: Option<String>,
    async_mode: FunctionWebhookAsyncMode,
    web_server_port: Option<u32>,
    web_server_startup_timeout: Option<f32>,
    web_endpoint_docs: bool,
    requires_proxy_auth: bool,
    ephemeral_suffix: Option<String>,
}

impl FunctionWebhook {
    /// Create a function-style webhook config.
    pub fn function() -> Self {
        Self {
            webhook_type: FunctionWebhookType::Function,
            ..Self::default()
        }
    }

    /// Create an ASGI-app webhook config.
    pub fn asgi_app() -> Self {
        Self {
            webhook_type: FunctionWebhookType::AsgiApp,
            ..Self::default()
        }
    }

    /// Create a WSGI-app webhook config.
    pub fn wsgi_app() -> Self {
        Self {
            webhook_type: FunctionWebhookType::WsgiApp,
            ..Self::default()
        }
    }

    /// Create a web-server webhook config.
    pub fn web_server() -> Self {
        Self {
            webhook_type: FunctionWebhookType::WebServer,
            ..Self::default()
        }
    }

    /// Set the HTTP method.
    pub fn with_method(mut self, method: impl Into<String>) -> Self {
        self.method = Some(method.into());
        self
    }

    /// Set the requested URL suffix.
    pub fn with_requested_suffix(mut self, requested_suffix: impl Into<String>) -> Self {
        self.requested_suffix = Some(requested_suffix.into());
        self
    }

    /// Set the async mode.
    pub fn with_async_mode(mut self, async_mode: FunctionWebhookAsyncMode) -> Self {
        self.async_mode = async_mode;
        self
    }

    /// Set the web server port.
    pub fn with_web_server_port(mut self, web_server_port: u32) -> Self {
        self.web_server_port = Some(web_server_port);
        self
    }

    /// Set the web server startup timeout in seconds.
    pub fn with_web_server_startup_timeout(mut self, timeout_secs: f32) -> Self {
        self.web_server_startup_timeout = Some(timeout_secs);
        self
    }

    /// Enable endpoint docs.
    pub fn with_web_endpoint_docs(mut self, enabled: bool) -> Self {
        self.web_endpoint_docs = enabled;
        self
    }

    /// Require proxy auth.
    pub fn with_requires_proxy_auth(mut self, requires_proxy_auth: bool) -> Self {
        self.requires_proxy_auth = requires_proxy_auth;
        self
    }

    /// Set the ephemeral URL suffix.
    pub fn with_ephemeral_suffix(mut self, ephemeral_suffix: impl Into<String>) -> Self {
        self.ephemeral_suffix = Some(ephemeral_suffix.into());
        self
    }

    pub(crate) fn to_proto(&self) -> Result<api::WebhookConfig> {
        if let Some(method) = self.method.as_deref() {
            validate_non_empty("webhook method", method)?;
        }
        if let Some(requested_suffix) = self.requested_suffix.as_deref() {
            validate_non_empty("webhook requested suffix", requested_suffix)?;
        }
        if let Some(ephemeral_suffix) = self.ephemeral_suffix.as_deref() {
            validate_non_empty("webhook ephemeral suffix", ephemeral_suffix)?;
        }
        if let Some(timeout) = self.web_server_startup_timeout
            && (!timeout.is_finite() || timeout <= 0.0)
        {
            return Err(Error::Invalid(
                "web server startup timeout must be a finite value > 0".to_string(),
            ));
        }

        Ok(api::WebhookConfig {
            r#type: self.webhook_type.as_proto(),
            method: self.method.clone().unwrap_or_default(),
            requested_suffix: self.requested_suffix.clone().unwrap_or_default(),
            async_mode: self.async_mode.as_proto(),
            custom_domains: Vec::new(),
            web_server_port: self.web_server_port.unwrap_or_default(),
            web_server_startup_timeout: self.web_server_startup_timeout.unwrap_or_default(),
            web_endpoint_docs: self.web_endpoint_docs,
            requires_proxy_auth: self.requires_proxy_auth,
            ephemeral_suffix: self.ephemeral_suffix.clone().unwrap_or_default(),
        })
    }
}

/// Typed volume-mount authoring config for functions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionVolumeMount {
    volume_id: String,
    mount_path: String,
    allow_background_commits: bool,
    read_only: bool,
}

impl FunctionVolumeMount {
    /// Create a function volume mount.
    pub fn new(volume_id: impl Into<String>, mount_path: impl Into<String>) -> Self {
        Self {
            volume_id: volume_id.into(),
            mount_path: mount_path.into(),
            allow_background_commits: false,
            read_only: false,
        }
    }

    /// Set whether background commits are allowed.
    pub fn with_allow_background_commits(mut self, allow_background_commits: bool) -> Self {
        self.allow_background_commits = allow_background_commits;
        self
    }

    /// Set read-only mode.
    pub fn with_read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    pub(crate) fn to_proto(&self) -> Result<api::VolumeMount> {
        validate_non_empty("volume_id", &self.volume_id)?;
        validate_non_empty("mount_path", &self.mount_path)?;

        Ok(api::VolumeMount {
            volume_id: self.volume_id.clone(),
            mount_path: self.mount_path.clone(),
            allow_background_commits: self.allow_background_commits,
            read_only: self.read_only,
        })
    }
}

/// Typed cloud-bucket mount authoring config for functions.
#[derive(Debug, Clone)]
pub struct FunctionCloudBucketMount {
    mount_path: String,
    config: CloudBucketMount,
}

impl FunctionCloudBucketMount {
    /// Create a function cloud-bucket mount.
    pub fn new(mount_path: impl Into<String>, config: CloudBucketMount) -> Self {
        Self {
            mount_path: mount_path.into(),
            config,
        }
    }

    pub(crate) fn to_proto(&self) -> Result<api::CloudBucketMount> {
        validate_non_empty("mount_path", &self.mount_path)?;
        self.config.to_proto(&self.mount_path)
    }
}

/// Typed method metadata for class service precreate/create helpers.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionMethodDefinition {
    pub method_name: String,
    pub function_name: String,
    pub function_kind: FunctionKind,
    pub webhook: Option<FunctionWebhook>,
    pub supported_input_formats: Vec<FunctionDataFormat>,
    pub supported_output_formats: Vec<FunctionDataFormat>,
}

impl FunctionMethodDefinition {
    /// Create a method definition for class-service metadata.
    pub fn new(
        method_name: impl Into<String>,
        function_name: impl Into<String>,
        function_kind: FunctionKind,
    ) -> Self {
        Self {
            method_name: method_name.into(),
            function_name: function_name.into(),
            function_kind,
            webhook: None,
            supported_input_formats: Vec::new(),
            supported_output_formats: Vec::new(),
        }
    }

    /// Set method webhook configuration.
    pub fn with_webhook(mut self, webhook: FunctionWebhook) -> Self {
        self.webhook = Some(webhook);
        self
    }

    /// Replace supported input formats.
    pub fn with_supported_input_formats(
        mut self,
        supported_input_formats: Vec<FunctionDataFormat>,
    ) -> Self {
        self.supported_input_formats = supported_input_formats;
        self
    }

    /// Replace supported output formats.
    pub fn with_supported_output_formats(
        mut self,
        supported_output_formats: Vec<FunctionDataFormat>,
    ) -> Self {
        self.supported_output_formats = supported_output_formats;
        self
    }

    fn to_proto_value(&self) -> Result<api::MethodDefinition> {
        validate_non_empty("method_name", &self.method_name)?;
        validate_non_empty("method function_name", &self.function_name)?;

        Ok(api::MethodDefinition {
            function_name: self.function_name.clone(),
            function_type: self.function_kind.as_proto(),
            webhook_config: self
                .webhook
                .as_ref()
                .map(FunctionWebhook::to_proto)
                .transpose()?,
            web_url: String::new(),
            web_url_info: None,
            custom_domain_info: Vec::new(),
            function_schema: None,
            supported_input_formats: self
                .supported_input_formats
                .iter()
                .map(|format| format.as_proto())
                .collect(),
            supported_output_formats: self
                .supported_output_formats
                .iter()
                .map(|format| format.as_proto())
                .collect(),
        })
    }
}

/// Typed precreate request builder.
#[derive(Debug, Clone)]
pub struct FunctionPrecreateSpec {
    app_id: String,
    function_name: String,
    function_kind: FunctionKind,
    existing_function_id: Option<String>,
    webhook: Option<FunctionWebhook>,
    use_function_id: Option<String>,
    use_method_name: Option<String>,
    method_definitions: Vec<FunctionMethodDefinition>,
    supported_input_formats: Vec<FunctionDataFormat>,
    supported_output_formats: Vec<FunctionDataFormat>,
}

impl FunctionPrecreateSpec {
    /// Create a precreate spec.
    pub fn new(
        app_id: impl Into<String>,
        function_name: impl Into<String>,
        function_kind: FunctionKind,
    ) -> Self {
        Self {
            app_id: app_id.into(),
            function_name: function_name.into(),
            function_kind,
            existing_function_id: None,
            webhook: None,
            use_function_id: None,
            use_method_name: None,
            method_definitions: Vec::new(),
            supported_input_formats: Vec::new(),
            supported_output_formats: Vec::new(),
        }
    }

    /// Reuse an existing function id as the precreate base.
    pub fn with_existing_function_id(mut self, existing_function_id: impl Into<String>) -> Self {
        self.existing_function_id = Some(existing_function_id.into());
        self
    }

    /// Set webhook metadata for the function.
    pub fn with_webhook(mut self, webhook: FunctionWebhook) -> Self {
        self.webhook = Some(webhook);
        self
    }

    /// Set class-method invocation target function id.
    pub fn with_use_function_id(mut self, use_function_id: impl Into<String>) -> Self {
        self.use_function_id = Some(use_function_id.into());
        self
    }

    /// Set class-method invocation target method name.
    pub fn with_use_method_name(mut self, use_method_name: impl Into<String>) -> Self {
        self.use_method_name = Some(use_method_name.into());
        self
    }

    /// Add a method definition entry for class service functions.
    pub fn with_method_definition(mut self, method_definition: FunctionMethodDefinition) -> Self {
        self.method_definitions.push(method_definition);
        self
    }

    /// Replace supported input formats.
    pub fn with_supported_input_formats(
        mut self,
        supported_input_formats: Vec<FunctionDataFormat>,
    ) -> Self {
        self.supported_input_formats = supported_input_formats;
        self
    }

    /// Replace supported output formats.
    pub fn with_supported_output_formats(
        mut self,
        supported_output_formats: Vec<FunctionDataFormat>,
    ) -> Self {
        self.supported_output_formats = supported_output_formats;
        self
    }

    pub(crate) fn to_request(&self) -> Result<api::FunctionPrecreateRequest> {
        validate_non_empty("app_id", &self.app_id)?;
        validate_non_empty("function_name", &self.function_name)?;
        if let Some(existing_function_id) = self.existing_function_id.as_deref() {
            validate_non_empty("existing_function_id", existing_function_id)?;
        }
        if let Some(use_function_id) = self.use_function_id.as_deref() {
            validate_non_empty("use_function_id", use_function_id)?;
        }
        if let Some(use_method_name) = self.use_method_name.as_deref() {
            validate_non_empty("use_method_name", use_method_name)?;
        }

        let method_definitions = self
            .method_definitions
            .iter()
            .map(|definition| Ok((definition.method_name.clone(), definition.to_proto_value()?)))
            .collect::<Result<BTreeMap<_, _>>>()?;

        Ok(api::FunctionPrecreateRequest {
            app_id: self.app_id.clone(),
            function_name: self.function_name.clone(),
            existing_function_id: self.existing_function_id.clone().unwrap_or_default(),
            function_type: self.function_kind.as_proto(),
            webhook_config: self
                .webhook
                .as_ref()
                .map(FunctionWebhook::to_proto)
                .transpose()?,
            use_function_id: self.use_function_id.clone().unwrap_or_default(),
            use_method_name: self.use_method_name.clone().unwrap_or_default(),
            method_definitions: method_definitions.into_iter().collect(),
            function_schema: None,
            supported_input_formats: self
                .supported_input_formats
                .iter()
                .map(|format| format.as_proto())
                .collect(),
            supported_output_formats: self
                .supported_output_formats
                .iter()
                .map(|format| format.as_proto())
                .collect(),
        })
    }
}

/// Typed function definition builder used by `FunctionCreate`.
#[derive(Debug, Clone, Default)]
pub struct FunctionDefinition {
    module_name: String,
    function_name: String,
    image_id: Option<String>,
    function_serialized: Option<Vec<u8>>,
    definition_type: FunctionDefinitionType,
    function_kind: FunctionKind,
    mount_ids: Vec<String>,
    secret_ids: Vec<String>,
    volume_mounts: Vec<FunctionVolumeMount>,
    cloud_bucket_mounts: Vec<FunctionCloudBucketMount>,
    retries: Option<Retries>,
    schedule: Option<Schedule>,
    scheduler_placement: Option<SchedulerPlacement>,
    webhook: Option<FunctionWebhook>,
    concurrency_limit: Option<u32>,
    timeout_secs: Option<u32>,
    task_idle_timeout_secs: Option<u32>,
    warm_pool_size: Option<u32>,
    buffer_containers: Option<u32>,
    max_concurrent_inputs: Option<u32>,
    target_concurrent_inputs: Option<u32>,
    batch_max_size: Option<u32>,
    batch_linger_ms: Option<u64>,
    cloud_provider: Option<String>,
    startup_timeout_secs: Option<u32>,
    is_class: bool,
    is_method: bool,
    use_function_id: Option<String>,
    use_method_name: Option<String>,
    method_definitions: Vec<FunctionMethodDefinition>,
    supported_input_formats: Vec<FunctionDataFormat>,
    supported_output_formats: Vec<FunctionDataFormat>,
}

impl FunctionDefinition {
    /// Create a function definition payload with the required module/function names.
    pub fn new(module_name: impl Into<String>, function_name: impl Into<String>) -> Self {
        Self {
            module_name: module_name.into(),
            function_name: function_name.into(),
            ..Self::default()
        }
    }

    /// Set the function image id.
    pub fn with_image_id(mut self, image_id: impl Into<String>) -> Self {
        self.image_id = Some(image_id.into());
        self
    }

    /// Set the serialized function payload.
    pub fn with_function_serialized(mut self, function_serialized: Vec<u8>) -> Self {
        self.function_serialized = Some(function_serialized);
        self
    }

    /// Set the function definition type.
    pub fn with_definition_type(mut self, definition_type: FunctionDefinitionType) -> Self {
        self.definition_type = definition_type;
        self
    }

    /// Set the function kind.
    pub fn with_function_kind(mut self, function_kind: FunctionKind) -> Self {
        self.function_kind = function_kind;
        self
    }

    /// Replace mount ids.
    pub fn with_mount_ids(mut self, mount_ids: Vec<String>) -> Self {
        self.mount_ids = mount_ids;
        self
    }

    /// Replace secret ids.
    pub fn with_secret_ids(mut self, secret_ids: Vec<String>) -> Self {
        self.secret_ids = secret_ids;
        self
    }

    /// Add a volume mount.
    pub fn with_volume_mount(mut self, volume_mount: FunctionVolumeMount) -> Self {
        self.volume_mounts.push(volume_mount);
        self
    }

    /// Add a cloud bucket mount.
    pub fn with_cloud_bucket_mount(mut self, cloud_bucket_mount: FunctionCloudBucketMount) -> Self {
        self.cloud_bucket_mounts.push(cloud_bucket_mount);
        self
    }

    /// Set retries.
    pub fn with_retries(mut self, retries: Retries) -> Self {
        self.retries = Some(retries);
        self
    }

    /// Set schedule.
    pub fn with_schedule(mut self, schedule: Schedule) -> Self {
        self.schedule = Some(schedule);
        self
    }

    /// Set scheduler placement.
    pub fn with_scheduler_placement(mut self, scheduler_placement: SchedulerPlacement) -> Self {
        self.scheduler_placement = Some(scheduler_placement);
        self
    }

    /// Set webhook config.
    pub fn with_webhook(mut self, webhook: FunctionWebhook) -> Self {
        self.webhook = Some(webhook);
        self
    }

    /// Set concurrency limit.
    pub fn with_concurrency_limit(mut self, concurrency_limit: u32) -> Self {
        self.concurrency_limit = Some(concurrency_limit);
        self
    }

    /// Set timeout in seconds.
    pub fn with_timeout_secs(mut self, timeout_secs: u32) -> Self {
        self.timeout_secs = Some(timeout_secs);
        self
    }

    /// Set task idle timeout in seconds.
    pub fn with_task_idle_timeout_secs(mut self, task_idle_timeout_secs: u32) -> Self {
        self.task_idle_timeout_secs = Some(task_idle_timeout_secs);
        self
    }

    /// Set warm pool size.
    pub fn with_warm_pool_size(mut self, warm_pool_size: u32) -> Self {
        self.warm_pool_size = Some(warm_pool_size);
        self
    }

    /// Set buffer container count.
    pub fn with_buffer_containers(mut self, buffer_containers: u32) -> Self {
        self.buffer_containers = Some(buffer_containers);
        self
    }

    /// Set max concurrent inputs.
    pub fn with_max_concurrent_inputs(mut self, max_concurrent_inputs: u32) -> Self {
        self.max_concurrent_inputs = Some(max_concurrent_inputs);
        self
    }

    /// Set target concurrent inputs.
    pub fn with_target_concurrent_inputs(mut self, target_concurrent_inputs: u32) -> Self {
        self.target_concurrent_inputs = Some(target_concurrent_inputs);
        self
    }

    /// Set batch max size.
    pub fn with_batch_max_size(mut self, batch_max_size: u32) -> Self {
        self.batch_max_size = Some(batch_max_size);
        self
    }

    /// Set batch linger in milliseconds.
    pub fn with_batch_linger_ms(mut self, batch_linger_ms: u64) -> Self {
        self.batch_linger_ms = Some(batch_linger_ms);
        self
    }

    /// Set cloud provider string.
    pub fn with_cloud_provider(mut self, cloud_provider: impl Into<String>) -> Self {
        self.cloud_provider = Some(cloud_provider.into());
        self
    }

    /// Set startup timeout in seconds.
    pub fn with_startup_timeout_secs(mut self, startup_timeout_secs: u32) -> Self {
        self.startup_timeout_secs = Some(startup_timeout_secs);
        self
    }

    /// Mark this definition as class service metadata.
    pub fn with_is_class(mut self, is_class: bool) -> Self {
        self.is_class = is_class;
        self
    }

    /// Mark this definition as method metadata.
    pub fn with_is_method(mut self, is_method: bool) -> Self {
        self.is_method = is_method;
        self
    }

    /// Set use_function_id for class method invocation.
    pub fn with_use_function_id(mut self, use_function_id: impl Into<String>) -> Self {
        self.use_function_id = Some(use_function_id.into());
        self
    }

    /// Set use_method_name for class method invocation.
    pub fn with_use_method_name(mut self, use_method_name: impl Into<String>) -> Self {
        self.use_method_name = Some(use_method_name.into());
        self
    }

    /// Add a method definition entry.
    pub fn with_method_definition(mut self, method_definition: FunctionMethodDefinition) -> Self {
        self.method_definitions.push(method_definition);
        self
    }

    /// Replace supported input formats.
    pub fn with_supported_input_formats(
        mut self,
        supported_input_formats: Vec<FunctionDataFormat>,
    ) -> Self {
        self.supported_input_formats = supported_input_formats;
        self
    }

    /// Replace supported output formats.
    pub fn with_supported_output_formats(
        mut self,
        supported_output_formats: Vec<FunctionDataFormat>,
    ) -> Self {
        self.supported_output_formats = supported_output_formats;
        self
    }

    pub(crate) fn to_proto_function(&self, allow_sparse_base: bool) -> Result<api::Function> {
        validate_non_empty("module_name", &self.module_name)?;
        validate_non_empty("function_name", &self.function_name)?;
        if !allow_sparse_base {
            let image_id = self.image_id.as_deref().ok_or_else(|| {
                Error::Invalid(
                    "image_id is required when creating a function without existing_function_id"
                        .to_string(),
                )
            })?;
            validate_non_empty("image_id", image_id)?;
            if self
                .function_serialized
                .as_ref()
                .is_none_or(|payload| payload.is_empty())
            {
                return Err(Error::Invalid(
                    "function_serialized is required when creating a function without existing_function_id"
                        .to_string(),
                ));
            }
        }
        if let Some(image_id) = self.image_id.as_deref() {
            validate_non_empty("image_id", image_id)?;
        }
        if let Some(cloud_provider) = self.cloud_provider.as_deref() {
            validate_non_empty("cloud_provider", cloud_provider)?;
        }
        if let Some(use_function_id) = self.use_function_id.as_deref() {
            validate_non_empty("use_function_id", use_function_id)?;
        }
        if let Some(use_method_name) = self.use_method_name.as_deref() {
            validate_non_empty("use_method_name", use_method_name)?;
        }

        let supported_input_formats = self.resolved_supported_input_formats();
        let supported_output_formats = self.resolved_supported_output_formats();

        let method_definitions = self
            .method_definitions
            .iter()
            .map(|definition| Ok((definition.method_name.clone(), definition.to_proto_value()?)))
            .collect::<Result<BTreeMap<_, _>>>()?;

        let autoscaler_settings = api::AutoscalerSettings {
            min_containers: self.warm_pool_size,
            max_containers: self.concurrency_limit,
            buffer_containers: self.buffer_containers,
            scaleup_window: None,
            scaledown_window: self.task_idle_timeout_secs,
        };

        Ok(api::Function {
            module_name: self.module_name.clone(),
            function_name: self.function_name.clone(),
            implementation_name: self.function_name.clone(),
            mount_ids: self.mount_ids.clone(),
            image_id: self.image_id.clone().unwrap_or_default(),
            function_serialized: self.function_serialized.clone().unwrap_or_default(),
            definition_type: self.definition_type.as_proto(),
            function_type: self.function_kind.as_proto(),
            secret_ids: self.secret_ids.clone(),
            webhook_config: self
                .webhook
                .as_ref()
                .map(FunctionWebhook::to_proto)
                .transpose()?,
            retry_policy: self
                .retries
                .as_ref()
                .map(api::FunctionRetryPolicy::try_from)
                .transpose()?,
            concurrency_limit: self.concurrency_limit.unwrap_or_default(),
            timeout_secs: self.timeout_secs.unwrap_or_default(),
            task_idle_timeout_secs: self.task_idle_timeout_secs.unwrap_or_default(),
            warm_pool_size: self.warm_pool_size.unwrap_or_default(),
            volume_mounts: self
                .volume_mounts
                .iter()
                .map(FunctionVolumeMount::to_proto)
                .collect::<Result<Vec<_>>>()?,
            cloud_bucket_mounts: self
                .cloud_bucket_mounts
                .iter()
                .map(FunctionCloudBucketMount::to_proto)
                .collect::<Result<Vec<_>>>()?,
            max_concurrent_inputs: self.max_concurrent_inputs.unwrap_or_default(),
            is_class: self.is_class,
            is_method: self.is_method,
            use_function_id: self.use_function_id.clone().unwrap_or_default(),
            use_method_name: self.use_method_name.clone().unwrap_or_default(),
            batch_max_size: self.batch_max_size.unwrap_or_default(),
            batch_linger_ms: self.batch_linger_ms.unwrap_or_default(),
            target_concurrent_inputs: self.target_concurrent_inputs.unwrap_or_default(),
            experimental_buffer_containers: self.buffer_containers.unwrap_or_default(),
            schedule: self
                .schedule
                .as_ref()
                .map(api::Schedule::try_from)
                .transpose()?,
            method_definitions: method_definitions.clone().into_iter().collect(),
            method_definitions_set: !method_definitions.is_empty(),
            cloud_provider_str: self.cloud_provider.clone().unwrap_or_default(),
            scheduler_placement: self
                .scheduler_placement
                .as_ref()
                .map(api::SchedulerPlacement::try_from)
                .transpose()?,
            autoscaler_settings: Some(autoscaler_settings),
            startup_timeout_secs: self.startup_timeout_secs.unwrap_or_default(),
            supported_input_formats: supported_input_formats
                .iter()
                .map(|format| format.as_proto())
                .collect(),
            supported_output_formats: supported_output_formats
                .iter()
                .map(|format| format.as_proto())
                .collect(),
            ..Default::default()
        })
    }

    #[cfg(test)]
    pub(crate) fn to_proto_function_data(
        &self,
        allow_sparse_base: bool,
    ) -> Result<api::FunctionData> {
        let function = self.to_proto_function(allow_sparse_base)?;
        let supported_input_formats = self.resolved_supported_input_formats();
        let supported_output_formats = self.resolved_supported_output_formats();
        let method_definitions = self
            .method_definitions
            .iter()
            .map(|definition| Ok((definition.method_name.clone(), definition.to_proto_value()?)))
            .collect::<Result<BTreeMap<_, _>>>()?;

        let autoscaler_settings = api::AutoscalerSettings {
            min_containers: self.warm_pool_size,
            max_containers: self.concurrency_limit,
            buffer_containers: self.buffer_containers,
            scaleup_window: None,
            scaledown_window: self.task_idle_timeout_secs,
        };

        Ok(api::FunctionData {
            module_name: self.module_name.clone(),
            function_name: self.function_name.clone(),
            implementation_name: self.function_name.clone(),
            function_type: self.function_kind.as_proto(),
            warm_pool_size: self.warm_pool_size.unwrap_or_default(),
            concurrency_limit: self.concurrency_limit.unwrap_or_default(),
            task_idle_timeout_secs: self.task_idle_timeout_secs.unwrap_or_default(),
            experimental_buffer_containers: self.buffer_containers.unwrap_or_default(),
            timeout_secs: self.timeout_secs.unwrap_or_default(),
            webhook_config: self
                .webhook
                .as_ref()
                .map(FunctionWebhook::to_proto)
                .transpose()?,
            method_definitions: method_definitions.clone().into_iter().collect(),
            method_definitions_set: !method_definitions.is_empty(),
            is_class: self.is_class,
            is_method: self.is_method,
            use_function_id: self.use_function_id.clone().unwrap_or_default(),
            use_method_name: self.use_method_name.clone().unwrap_or_default(),
            ranked_functions: vec![api::function_data::RankedFunction {
                rank: 0,
                function: Some(function),
            }],
            schedule: self
                .schedule
                .as_ref()
                .map(api::Schedule::try_from)
                .transpose()?,
            autoscaler_settings: Some(autoscaler_settings),
            startup_timeout_secs: self.startup_timeout_secs.unwrap_or_default(),
            supported_input_formats: supported_input_formats
                .iter()
                .map(|format| format.as_proto())
                .collect(),
            supported_output_formats: supported_output_formats
                .iter()
                .map(|format| format.as_proto())
                .collect(),
            ..Default::default()
        })
    }

    pub(crate) fn to_precreate_spec(
        &self,
        app_id: impl Into<String>,
        function_tag: impl Into<String>,
        existing_function_id: Option<&str>,
    ) -> FunctionPrecreateSpec {
        let mut spec = FunctionPrecreateSpec::new(app_id, function_tag, self.function_kind)
            .with_supported_input_formats(self.resolved_supported_input_formats())
            .with_supported_output_formats(self.resolved_supported_output_formats());

        if let Some(existing_function_id) = existing_function_id {
            spec = spec.with_existing_function_id(existing_function_id.to_string());
        }
        if let Some(webhook) = self.webhook.clone() {
            spec = spec.with_webhook(webhook);
        }
        if let Some(use_function_id) = self.use_function_id.as_deref() {
            spec = spec.with_use_function_id(use_function_id.to_string());
        }
        if let Some(use_method_name) = self.use_method_name.as_deref() {
            spec = spec.with_use_method_name(use_method_name.to_string());
        }
        for method_definition in self.method_definitions.iter().cloned() {
            spec = spec.with_method_definition(method_definition);
        }

        spec
    }

    fn resolved_supported_input_formats(&self) -> Vec<FunctionDataFormat> {
        if self.supported_input_formats.is_empty() {
            vec![FunctionDataFormat::Pickle, FunctionDataFormat::Cbor]
        } else {
            self.supported_input_formats.clone()
        }
    }

    fn resolved_supported_output_formats(&self) -> Vec<FunctionDataFormat> {
        if self.supported_output_formats.is_empty() {
            vec![FunctionDataFormat::Pickle, FunctionDataFormat::Cbor]
        } else {
            self.supported_output_formats.clone()
        }
    }
}

/// Typed function-create request builder.
#[derive(Debug, Clone)]
pub struct FunctionCreateSpec {
    app_id: String,
    definition: FunctionDefinition,
    existing_function_id: Option<String>,
    app_name: Option<String>,
}

impl FunctionCreateSpec {
    /// Create a function-create spec.
    pub fn new(app_id: impl Into<String>, definition: FunctionDefinition) -> Self {
        Self {
            app_id: app_id.into(),
            definition,
            existing_function_id: None,
            app_name: None,
        }
    }

    /// Reuse an existing function id as the create/update base.
    pub fn with_existing_function_id(mut self, existing_function_id: impl Into<String>) -> Self {
        self.existing_function_id = Some(existing_function_id.into());
        self
    }

    /// Set the logical app name carried in the function payload.
    pub fn with_app_name(mut self, app_name: impl Into<String>) -> Self {
        self.app_name = Some(app_name.into());
        self
    }

    #[allow(deprecated)]
    pub(crate) fn to_request(&self) -> Result<api::FunctionCreateRequest> {
        validate_non_empty("app_id", &self.app_id)?;
        if let Some(existing_function_id) = self.existing_function_id.as_deref() {
            validate_non_empty("existing_function_id", existing_function_id)?;
        }
        if let Some(app_name) = self.app_name.as_deref() {
            validate_non_empty("app_name", app_name)?;
        }

        let allow_sparse_base = self.existing_function_id.is_some();
        let mut function = self.definition.to_proto_function(allow_sparse_base)?;
        if let Some(app_name) = self.app_name.as_deref() {
            function.app_name = app_name.to_string();
        }
        Ok(api::FunctionCreateRequest {
            function: Some(function),
            app_id: self.app_id.clone(),
            schedule: None,
            existing_function_id: self.existing_function_id.clone().unwrap_or_default(),
            function_data: None,
        })
    }
}

/// Typed method reference for class creation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassMethodBinding {
    pub function_name: String,
    pub function_id: String,
}

impl ClassMethodBinding {
    /// Create a class method binding.
    pub fn new(function_name: impl Into<String>, function_id: impl Into<String>) -> Self {
        Self {
            function_name: function_name.into(),
            function_id: function_id.into(),
        }
    }

    fn to_proto(&self) -> Result<api::ClassMethod> {
        validate_non_empty("class method function_name", &self.function_name)?;
        validate_non_empty("class method function_id", &self.function_id)?;
        Ok(api::ClassMethod {
            function_name: self.function_name.clone(),
            function_id: self.function_id.clone(),
            function_handle_metadata: None,
        })
    }
}

/// Typed class-create request builder.
#[derive(Debug, Clone)]
pub struct ClassCreateSpec {
    app_id: String,
    methods: Vec<ClassMethodBinding>,
    existing_class_id: Option<String>,
    only_class_function: bool,
}

impl ClassCreateSpec {
    /// Create a class-create spec.
    pub fn new(app_id: impl Into<String>) -> Self {
        Self {
            app_id: app_id.into(),
            methods: Vec::new(),
            existing_class_id: None,
            only_class_function: true,
        }
    }

    /// Add a class method binding.
    pub fn with_method(mut self, method: ClassMethodBinding) -> Self {
        self.methods.push(method);
        self
    }

    /// Reuse an existing class id as the create/update base.
    pub fn with_existing_class_id(mut self, existing_class_id: impl Into<String>) -> Self {
        self.existing_class_id = Some(existing_class_id.into());
        self
    }

    /// Set `only_class_function`.
    pub fn with_only_class_function(mut self, only_class_function: bool) -> Self {
        self.only_class_function = only_class_function;
        self
    }

    pub(crate) fn to_request(&self) -> Result<api::ClassCreateRequest> {
        validate_non_empty("app_id", &self.app_id)?;
        if self.methods.is_empty() {
            return Err(Error::Invalid(
                "class create requires at least one method binding".to_string(),
            ));
        }
        if let Some(existing_class_id) = self.existing_class_id.as_deref() {
            validate_non_empty("existing_class_id", existing_class_id)?;
        }

        Ok(api::ClassCreateRequest {
            app_id: self.app_id.clone(),
            existing_class_id: self.existing_class_id.clone().unwrap_or_default(),
            methods: self
                .methods
                .iter()
                .map(ClassMethodBinding::to_proto)
                .collect::<Result<Vec<_>>>()?,
            only_class_function: self.only_class_function,
        })
    }
}

/// Typed function warning category returned by precreate/create APIs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FunctionCreateWarningType {
    Unspecified,
    ClientDeprecation,
    ResourceLimit,
    FunctionConfiguration,
    Unknown(i32),
}

/// Typed warning returned by precreate/create APIs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionCreateWarning {
    pub warning_type: FunctionCreateWarningType,
    pub message: String,
}

/// Typed function-handle metadata surfaced by precreate/create helpers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FunctionHandleInfo {
    pub function_name: Option<String>,
    pub web_url: Option<String>,
    pub use_function_id: Option<String>,
    pub use_method_name: Option<String>,
    pub definition_id: Option<String>,
    pub max_object_size_bytes: Option<u64>,
    pub supported_input_formats: Vec<FunctionDataFormat>,
    pub supported_output_formats: Vec<FunctionDataFormat>,
}

impl FunctionHandleInfo {
    pub(crate) fn from_proto(metadata: &api::FunctionHandleMetadata) -> Result<Self> {
        Ok(Self {
            function_name: optional_non_empty(&metadata.function_name),
            web_url: optional_non_empty(&metadata.web_url),
            use_function_id: optional_non_empty(&metadata.use_function_id),
            use_method_name: optional_non_empty(&metadata.use_method_name),
            definition_id: optional_non_empty(&metadata.definition_id),
            max_object_size_bytes: metadata.max_object_size_bytes,
            supported_input_formats: metadata
                .supported_input_formats
                .iter()
                .copied()
                .map(FunctionDataFormat::try_from)
                .collect::<Result<Vec<_>>>()?,
            supported_output_formats: metadata
                .supported_output_formats
                .iter()
                .copied()
                .map(FunctionDataFormat::try_from)
                .collect::<Result<Vec<_>>>()?,
        })
    }
}

/// Typed result of `FunctionPrecreate`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionPrecreateResult {
    pub function_id: String,
    pub handle_info: Option<FunctionHandleInfo>,
}

impl FunctionPrecreateResult {
    pub(crate) fn from_proto(response: api::FunctionPrecreateResponse) -> Result<Self> {
        Ok(Self {
            function_id: response.function_id,
            handle_info: response
                .handle_metadata
                .as_ref()
                .map(FunctionHandleInfo::from_proto)
                .transpose()?,
        })
    }
}

/// Typed result of `FunctionCreate`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionCreateResult {
    pub function_id: String,
    pub handle_info: Option<FunctionHandleInfo>,
    pub warnings: Vec<FunctionCreateWarning>,
}

impl FunctionCreateResult {
    pub(crate) fn from_proto(response: api::FunctionCreateResponse) -> Result<Self> {
        Ok(Self {
            function_id: response.function_id,
            handle_info: response
                .handle_metadata
                .as_ref()
                .map(FunctionHandleInfo::from_proto)
                .transpose()?,
            warnings: response
                .server_warnings
                .iter()
                .map(warning_from_proto)
                .collect(),
        })
    }
}

/// Typed class-handle metadata surfaced by class-create helpers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClassHandleInfo {
    pub class_function_id: Option<String>,
    pub methods: HashMap<String, String>,
}

impl ClassHandleInfo {
    pub(crate) fn from_proto(metadata: &api::ClassHandleMetadata) -> Self {
        Self {
            class_function_id: optional_non_empty(&metadata.class_function_id),
            methods: metadata
                .methods
                .iter()
                .filter_map(|method| {
                    let name = optional_non_empty(&method.function_name)?;
                    let id = optional_non_empty(&method.function_id)?;
                    Some((name, id))
                })
                .collect(),
        }
    }
}

/// Typed result of `ClassCreate`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassCreateResult {
    pub class_id: String,
    pub handle_info: Option<ClassHandleInfo>,
}

impl ClassCreateResult {
    pub(crate) fn from_proto(response: api::ClassCreateResponse) -> Self {
        Self {
            class_id: response.class_id,
            handle_info: response
                .handle_metadata
                .as_ref()
                .map(ClassHandleInfo::from_proto),
        }
    }
}

fn warning_from_proto(warning: &api::Warning) -> FunctionCreateWarning {
    let warning_type = match api::warning::WarningType::try_from(warning.r#type)
        .unwrap_or(api::warning::WarningType::Unspecified)
    {
        api::warning::WarningType::Unspecified => FunctionCreateWarningType::Unspecified,
        api::warning::WarningType::ClientDeprecation => {
            FunctionCreateWarningType::ClientDeprecation
        }
        api::warning::WarningType::ResourceLimit => FunctionCreateWarningType::ResourceLimit,
        api::warning::WarningType::FunctionConfiguration => {
            FunctionCreateWarningType::FunctionConfiguration
        }
    };

    FunctionCreateWarning {
        warning_type: if matches!(warning_type, FunctionCreateWarningType::Unspecified)
            && warning.r#type != api::warning::WarningType::Unspecified as i32
        {
            FunctionCreateWarningType::Unknown(warning.r#type)
        } else {
            warning_type
        },
        message: warning.message.clone(),
    }
}

fn validate_non_empty(label: &str, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        Err(Error::Invalid(format!("{label} cannot be empty")))
    } else {
        Ok(())
    }
}

fn optional_non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ClassCreateSpec, ClassHandleInfo, ClassMethodBinding, FunctionCreateSpec,
        FunctionDataFormat, FunctionDefinition, FunctionDefinitionType, FunctionHandleInfo,
        FunctionKind, FunctionMethodDefinition, FunctionPrecreateSpec, FunctionWebhook,
    };
    use crate::authoring::{Cron, Retries, Schedule, SchedulerPlacement};
    use crate::cloud_bucket_mount::CloudBucketMount;

    #[test]
    fn precreate_request_maps_method_definitions_and_formats() {
        let request = FunctionPrecreateSpec::new("ap-123", "MyCls.*", FunctionKind::Function)
            .with_existing_function_id("fu-existing")
            .with_use_function_id("fu-class")
            .with_use_method_name("predict")
            .with_webhook(FunctionWebhook::function().with_method("POST"))
            .with_method_definition(
                FunctionMethodDefinition::new("predict", "predict", FunctionKind::Function)
                    .with_supported_input_formats(vec![FunctionDataFormat::Cbor])
                    .with_supported_output_formats(vec![FunctionDataFormat::Pickle]),
            )
            .with_supported_input_formats(vec![FunctionDataFormat::Cbor])
            .with_supported_output_formats(vec![FunctionDataFormat::Pickle])
            .to_request()
            .unwrap();

        assert_eq!(request.app_id, "ap-123");
        assert_eq!(request.function_name, "MyCls.*");
        assert_eq!(request.existing_function_id, "fu-existing");
        assert_eq!(request.use_function_id, "fu-class");
        assert_eq!(request.use_method_name, "predict");
        assert_eq!(request.supported_input_formats.len(), 1);
        assert_eq!(request.supported_output_formats.len(), 1);
        assert!(request.method_definitions.contains_key("predict"));
    }

    #[test]
    fn create_request_maps_authoring_metadata() {
        let definition = FunctionDefinition::new("pkg.worker", "inference")
            .with_image_id("im-123")
            .with_function_serialized(vec![1, 2, 3])
            .with_definition_type(FunctionDefinitionType::Serialized)
            .with_function_kind(FunctionKind::Function)
            .with_mount_ids(vec!["mo-1".to_string()])
            .with_secret_ids(vec!["st-1".to_string()])
            .with_volume_mount(
                super::FunctionVolumeMount::new("vo-1", "/vol").with_allow_background_commits(true),
            )
            .with_cloud_bucket_mount(super::FunctionCloudBucketMount::new(
                "/bucket",
                CloudBucketMount::new("bucket"),
            ))
            .with_retries(Retries::new(3))
            .with_schedule(Schedule::from(
                Cron::new("*/5 * * * *").with_timezone("UTC"),
            ))
            .with_scheduler_placement(
                SchedulerPlacement::new()
                    .with_region("us-east-1")
                    .with_nonpreemptible(true),
            )
            .with_webhook(FunctionWebhook::function().with_method("POST"))
            .with_concurrency_limit(4)
            .with_timeout_secs(60)
            .with_task_idle_timeout_secs(30)
            .with_warm_pool_size(2)
            .with_buffer_containers(1)
            .with_max_concurrent_inputs(16)
            .with_target_concurrent_inputs(8)
            .with_batch_max_size(10)
            .with_batch_linger_ms(50)
            .with_cloud_provider("aws")
            .with_startup_timeout_secs(25)
            .with_supported_input_formats(vec![FunctionDataFormat::Cbor])
            .with_supported_output_formats(vec![FunctionDataFormat::Pickle]);

        let request = FunctionCreateSpec::new("ap-123", definition)
            .with_app_name("demo-app")
            .to_request()
            .unwrap();
        let function = request.function.unwrap();
        assert_eq!(request.app_id, "ap-123");
        assert_eq!(function.module_name, "pkg.worker");
        assert_eq!(function.function_name, "inference");
        assert_eq!(function.implementation_name, "inference");
        assert_eq!(function.app_name, "demo-app");
        assert_eq!(function.image_id, "im-123");
        assert_eq!(function.mount_ids, vec!["mo-1".to_string()]);
        assert_eq!(function.secret_ids, vec!["st-1".to_string()]);
        assert_eq!(function.volume_mounts.len(), 1);
        assert_eq!(function.cloud_bucket_mounts.len(), 1);
        assert!(request.function_data.is_none());
    }

    #[test]
    fn create_request_allows_sparse_payload_with_existing_function_id() {
        let definition = FunctionDefinition::new("pkg.worker", "inference");
        let request = FunctionCreateSpec::new("ap-123", definition)
            .with_existing_function_id("fu-existing")
            .to_request()
            .unwrap();
        let function = request.function.unwrap();

        assert_eq!(request.existing_function_id, "fu-existing");
        assert!(function.image_id.is_empty());
        assert!(function.function_serialized.is_empty());
    }

    #[test]
    fn create_request_defaults_supported_formats_for_plain_functions() {
        let request = FunctionCreateSpec::new(
            "ap-123",
            FunctionDefinition::new("pkg.worker", "inference")
                .with_image_id("im-123")
                .with_function_serialized(vec![1, 2, 3]),
        )
        .to_request()
        .unwrap();

        let function = request.function.unwrap();
        let function_data = FunctionDefinition::new("pkg.worker", "inference")
            .with_image_id("im-123")
            .with_function_serialized(vec![1, 2, 3])
            .to_proto_function_data(false)
            .unwrap();
        assert_eq!(
            function.supported_input_formats,
            vec![
                crate::api::DataFormat::Pickle as i32,
                crate::api::DataFormat::Cbor as i32,
            ]
        );
        assert_eq!(
            function.supported_output_formats,
            vec![
                crate::api::DataFormat::Pickle as i32,
                crate::api::DataFormat::Cbor as i32,
            ]
        );
        assert_eq!(
            function_data.supported_input_formats,
            function.supported_input_formats
        );
        assert_eq!(
            function_data.supported_output_formats,
            function.supported_output_formats
        );
    }

    #[test]
    fn class_create_request_requires_methods() {
        let error = ClassCreateSpec::new("ap-123").to_request().unwrap_err();
        assert_eq!(
            error.to_string(),
            "invalid input: class create requires at least one method binding"
        );
    }

    #[test]
    fn class_create_request_maps_method_bindings() {
        let request = ClassCreateSpec::new("ap-123")
            .with_existing_class_id("cs-1")
            .with_method(ClassMethodBinding::new("predict", "fu-1"))
            .to_request()
            .unwrap();

        assert_eq!(request.app_id, "ap-123");
        assert_eq!(request.existing_class_id, "cs-1");
        assert_eq!(request.methods.len(), 1);
        assert_eq!(request.methods[0].function_name, "predict");
        assert_eq!(request.methods[0].function_id, "fu-1");
        assert!(request.only_class_function);
    }

    #[test]
    fn function_handle_info_maps_supported_formats() {
        let metadata = crate::api::FunctionHandleMetadata {
            function_name: "predict".to_string(),
            web_url: "https://example.invalid".to_string(),
            use_function_id: "fu-1".to_string(),
            use_method_name: "run".to_string(),
            definition_id: "de-1".to_string(),
            max_object_size_bytes: Some(4096),
            supported_input_formats: vec![crate::api::DataFormat::Cbor as i32],
            supported_output_formats: vec![crate::api::DataFormat::Pickle as i32],
            ..Default::default()
        };

        let info = FunctionHandleInfo::from_proto(&metadata).unwrap();
        assert_eq!(info.function_name.as_deref(), Some("predict"));
        assert_eq!(info.web_url.as_deref(), Some("https://example.invalid"));
        assert_eq!(info.use_function_id.as_deref(), Some("fu-1"));
        assert_eq!(info.use_method_name.as_deref(), Some("run"));
        assert_eq!(info.definition_id.as_deref(), Some("de-1"));
        assert_eq!(info.max_object_size_bytes, Some(4096));
        assert_eq!(info.supported_input_formats, vec![FunctionDataFormat::Cbor]);
        assert_eq!(
            info.supported_output_formats,
            vec![FunctionDataFormat::Pickle]
        );
    }

    #[test]
    fn class_handle_info_maps_method_ids() {
        let metadata = crate::api::ClassHandleMetadata {
            class_function_id: "fu-class".to_string(),
            methods: vec![crate::api::ClassMethod {
                function_name: "predict".to_string(),
                function_id: "fu-method".to_string(),
                function_handle_metadata: None,
            }],
            class_function_metadata: None,
        };

        let info = ClassHandleInfo::from_proto(&metadata);
        assert_eq!(info.class_function_id.as_deref(), Some("fu-class"));
        assert_eq!(
            info.methods.get("predict").map(String::as_str),
            Some("fu-method")
        );
    }
}
