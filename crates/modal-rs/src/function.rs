//! Modal Function abstraction.
//!
//! This module implements *invoking deployed Modal functions* from Rust.
//!
//! Modal's primary client SDKs (Python/JS/Go) expose a `Function.remote()` API for
//! synchronous execution and `Function.spawn()` for asynchronous execution that
//! returns a `FunctionCall` handle.
//!
//! This Rust SDK mirrors that pattern:
//! - [`Function::remote`] performs a call and waits for the result.
//! - [`Function::spawn`] triggers a call and returns a [`FunctionCall`] handle.
//! - [`FunctionCall::poll`] checks for completion without blocking.
//! - [`Function::map`] / [`Function::starmap`] run multi-input invocations.
//! - [`Function::spawn_map`] / [`Function::spawn_starmap`] start async multi-input invocations.

use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use sha2::{Digest, Sha256};

use crate::api::{
    self, BlobCreateRequest, BlobGetRequest, DataFormat, FunctionCallCancelRequest,
    FunctionCallFromIdRequest, FunctionGetCallGraphRequest, FunctionGetCurrentStatsRequest,
    FunctionGetOutputsItem, FunctionGetOutputsRequest, FunctionGetRequest, FunctionInput,
};
use crate::app::{
    App, AppDeployOptions, AppDeployResult, AppPublishOptions, AppPublishResult, AppService,
    AppSetObjectsOptions,
};
use crate::client::{AppOptions, ModalClient};
use crate::error::{Error, Result};
use crate::function_authoring::{
    ClassCreateResult, ClassCreateSpec, FunctionCreateResult, FunctionCreateSpec,
    FunctionCreateWarning, FunctionDefinition, FunctionHandleInfo, FunctionPrecreateResult,
    FunctionPrecreateSpec,
};
use crate::{cbor, pickle};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Options for looking up a deployed function by name.
#[derive(Debug, Clone, Default)]
pub struct FunctionFromNameOptions {
    /// Override the Modal environment name.
    ///
    /// If omitted, the client's configured default environment is used, falling back to "main".
    pub environment_name: Option<String>,
}

impl FunctionFromNameOptions {
    /// Set the Modal environment name.
    pub fn with_environment_name(mut self, environment_name: impl Into<String>) -> Self {
        self.environment_name = Some(environment_name.into());
        self
    }
}

/// Release strategy for a prepared function deployment.
#[derive(Debug, Clone)]
pub enum PreparedFunctionReleaseMode {
    /// Publish the function through `AppPublish`.
    Publish(Box<AppPublishOptions>),
    /// Deploy the function through `AppSetObjects` + `AppDeploy`.
    Deploy(Box<AppDeployOptions>),
}

impl Default for PreparedFunctionReleaseMode {
    fn default() -> Self {
        Self::Publish(Box::default())
    }
}

/// Input for `FunctionService::deploy_prepared`.
#[derive(Debug, Clone)]
pub struct PreparedFunctionDeploymentSpec {
    pub app_name: String,
    pub function_tag: String,
    pub definition: FunctionDefinition,
    pub environment_name: Option<String>,
    pub existing_function_id: Option<String>,
    pub release: PreparedFunctionReleaseMode,
}

impl PreparedFunctionDeploymentSpec {
    /// Create a prepared deployment spec for one function tag in one app.
    pub fn new(
        app_name: impl Into<String>,
        function_tag: impl Into<String>,
        definition: FunctionDefinition,
    ) -> Self {
        Self {
            app_name: app_name.into(),
            function_tag: function_tag.into(),
            definition,
            environment_name: None,
            existing_function_id: None,
            release: PreparedFunctionReleaseMode::default(),
        }
    }

    /// Override the Modal environment name.
    pub fn with_environment_name(mut self, environment_name: impl Into<String>) -> Self {
        self.environment_name = Some(environment_name.into());
        self
    }

    /// Reuse an existing function id as the create/update base.
    pub fn with_existing_function_id(mut self, existing_function_id: impl Into<String>) -> Self {
        self.existing_function_id = Some(existing_function_id.into());
        self
    }

    /// Use `AppPublish` to release the function.
    pub fn with_publish_options(mut self, options: AppPublishOptions) -> Self {
        self.release = PreparedFunctionReleaseMode::Publish(Box::new(options));
        self
    }

    /// Use `AppDeploy` to release the function after indexing it in the app layout.
    pub fn with_deploy_options(mut self, options: AppDeployOptions) -> Self {
        self.release = PreparedFunctionReleaseMode::Deploy(Box::new(options));
        self
    }
}

/// Release metadata returned by `FunctionService::deploy_prepared`.
#[derive(Debug, Clone)]
pub enum PreparedFunctionReleaseResult {
    Publish(AppPublishResult),
    Deploy(AppDeployResult),
}

/// Result of deploying a prepared function artifact.
#[derive(Debug, Clone)]
pub struct PreparedFunctionDeploymentResult {
    pub app: App,
    pub function: Function,
    pub handle_info: Option<FunctionHandleInfo>,
    pub create_warnings: Vec<FunctionCreateWarning>,
    pub release: PreparedFunctionReleaseResult,
}

/// Current execution statistics for a function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionCurrentStats {
    /// Number of queued inputs waiting to run.
    pub backlog: u32,
    /// Total number of currently running tasks/containers.
    pub num_total_tasks: u32,
}

/// Typed autoscaler and scheduling overrides for a function.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FunctionSchedulingParams {
    /// Minimum number of containers to keep warm.
    pub min_containers: Option<u32>,
    /// Maximum number of containers to allow for the function.
    pub max_containers: Option<u32>,
    /// Additional buffer containers to keep ready.
    pub buffer_containers: Option<u32>,
    /// Container idle timeout before scale-down, in seconds.
    pub scaledown_window_secs: Option<u32>,
}

impl FunctionSchedulingParams {
    /// Set the minimum number of containers.
    pub fn with_min_containers(mut self, min_containers: u32) -> Self {
        self.min_containers = Some(min_containers);
        self
    }

    /// Set the maximum number of containers.
    pub fn with_max_containers(mut self, max_containers: u32) -> Self {
        self.max_containers = Some(max_containers);
        self
    }

    /// Set the number of buffer containers.
    pub fn with_buffer_containers(mut self, buffer_containers: u32) -> Self {
        self.buffer_containers = Some(buffer_containers);
        self
    }

    /// Set the scale-down window in seconds.
    pub fn with_scaledown_window_secs(mut self, scaledown_window_secs: u32) -> Self {
        self.scaledown_window_secs = Some(scaledown_window_secs);
        self
    }
}

/// A typed view of a function call graph returned by Modal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionCallGraph {
    pub inputs: Vec<FunctionCallGraphInput>,
    pub function_calls: Vec<FunctionCallGraphCall>,
}

/// Input-level status information inside a call graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionCallGraphInput {
    pub input_id: String,
    pub status: FunctionCallGraphStatus,
    pub function_call_id: Option<String>,
    pub task_id: Option<String>,
}

/// Function-call edges inside a call graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionCallGraphCall {
    pub function_call_id: String,
    pub parent_input_id: Option<String>,
    pub function_name: Option<String>,
    pub module_name: Option<String>,
}

/// Typed status values for call-graph inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FunctionCallGraphStatus {
    Unspecified,
    Success,
    Failure,
    Terminated,
    Timeout,
    InitFailure,
    InternalFailure,
    IdleTimeout,
}

/// A single decoded map output value.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionMapOutput<T> {
    pub index: i32,
    pub input_id: Option<String>,
    pub task_id: Option<String>,
    pub retry_count: u32,
    pub value: T,
}

/// Represents a deployed Modal Function.
#[derive(Debug, Clone)]
pub struct Function {
    id: String,
    app_name: String,
    name: String,
    environment: String,
    handle_metadata: Option<api::FunctionHandleMetadata>,
}

impl Function {
    pub(crate) fn new(
        id: impl Into<String>,
        app_name: impl Into<String>,
        name: impl Into<String>,
        environment: impl Into<String>,
        handle_metadata: Option<api::FunctionHandleMetadata>,
    ) -> Self {
        Self {
            id: id.into(),
            app_name: app_name.into(),
            name: name.into(),
            environment: environment.into(),
            handle_metadata,
        }
    }

    /// The function's object id (e.g. "fu-...").
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The app name this function is deployed under.
    pub fn app_name(&self) -> &str {
        &self.app_name
    }

    /// The function's deployment tag/name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The Modal environment name.
    pub fn environment(&self) -> &str {
        &self.environment
    }

    /// Handle metadata returned by Modal, when available.
    pub fn handle_metadata(&self) -> Option<&api::FunctionHandleMetadata> {
        self.handle_metadata.as_ref()
    }

    /// Retrieve current runtime statistics for this function.
    pub async fn current_stats(&self, client: &mut ModalClient) -> Result<FunctionCurrentStats> {
        let response = client
            .inner_mut()
            .function_get_current_stats(FunctionGetCurrentStatsRequest {
                function_id: self.id.clone(),
            })
            .await?
            .into_inner();

        Ok(function_current_stats_from_proto(&response))
    }

    /// Update autoscaler and scheduling overrides for this function.
    pub async fn update_scheduling_params(
        &self,
        client: &mut ModalClient,
        params: FunctionSchedulingParams,
    ) -> Result<()> {
        client
            .inner_mut()
            .function_update_scheduling_params(function_update_scheduling_request(&self.id, params))
            .await?;
        Ok(())
    }

    /// Invoke this function synchronously.
    ///
    /// `args` should be the *positional arguments tuple*.
    ///
    /// Examples:
    /// - No args: `()`
    /// - One arg: `(42,)` (note trailing comma)
    /// - Two args: `(1, 2)`
    pub async fn remote<Args, Ret>(&self, client: &mut ModalClient, args: Args) -> Result<Ret>
    where
        Args: Serialize,
        Ret: DeserializeOwned,
    {
        let mut call = self
            .invoke_unary(
                client,
                args,
                HashMap::<String, ()>::new(),
                api::FunctionCallInvocationType::Sync,
            )
            .await?;
        call.get(client, None, 0).await
    }

    /// Invoke this function synchronously with keyword arguments.
    ///
    /// `args` should be the positional-arguments tuple and `kwargs` should serialize to a
    /// `dict`-like structure (typically `HashMap<String, T>`).
    pub async fn remote_with<Args, Kwargs, Ret>(
        &self,
        client: &mut ModalClient,
        args: Args,
        kwargs: Kwargs,
    ) -> Result<Ret>
    where
        Args: Serialize,
        Kwargs: Serialize,
        Ret: DeserializeOwned,
    {
        let mut call = self
            .invoke_unary(client, args, kwargs, api::FunctionCallInvocationType::Sync)
            .await?;
        call.get(client, None, 0).await
    }

    /// Spawn this function asynchronously.
    ///
    /// Returns a [`FunctionCall`] that can be polled for completion.
    pub async fn spawn<Args>(&self, client: &mut ModalClient, args: Args) -> Result<FunctionCall>
    where
        Args: Serialize,
    {
        self.invoke_unary(
            client,
            args,
            HashMap::<String, ()>::new(),
            api::FunctionCallInvocationType::Async,
        )
        .await
    }

    /// Spawn this function asynchronously with keyword arguments.
    pub async fn spawn_with<Args, Kwargs>(
        &self,
        client: &mut ModalClient,
        args: Args,
        kwargs: Kwargs,
    ) -> Result<FunctionCall>
    where
        Args: Serialize,
        Kwargs: Serialize,
    {
        self.invoke_unary(client, args, kwargs, api::FunctionCallInvocationType::Async)
            .await
    }

    /// Invoke this function over multiple single-argument inputs and return ordered results.
    pub async fn map<Arg, Ret, I>(&self, client: &mut ModalClient, inputs: I) -> Result<Vec<Ret>>
    where
        Arg: Serialize,
        Ret: DeserializeOwned,
        I: IntoIterator<Item = Arg>,
    {
        let mut calls = Vec::new();
        for arg in inputs {
            calls.push(self.spawn(client, (arg,)).await?);
        }

        let mut outputs = Vec::with_capacity(calls.len());
        for mut call in calls {
            outputs.push(call.get(client, None, 0).await?);
        }
        Ok(outputs)
    }

    /// Invoke this function over multiple tuple-style argument payloads and return ordered results.
    pub async fn starmap<Args, Ret, I>(
        &self,
        client: &mut ModalClient,
        inputs: I,
    ) -> Result<Vec<Ret>>
    where
        Args: Serialize,
        Ret: DeserializeOwned,
        I: IntoIterator<Item = Args>,
    {
        let mut calls = Vec::new();
        for args in inputs {
            calls.push(self.spawn(client, args).await?);
        }

        let mut outputs = Vec::with_capacity(calls.len());
        for mut call in calls {
            outputs.push(call.get(client, None, 0).await?);
        }
        Ok(outputs)
    }

    /// Start an asynchronous map call over multiple single-argument inputs.
    pub async fn spawn_map<Arg, I>(
        &self,
        client: &mut ModalClient,
        inputs: I,
    ) -> Result<FunctionCall>
    where
        Arg: Serialize,
        I: IntoIterator<Item = Arg>,
    {
        self.invoke_map_single_arg(client, inputs, api::FunctionCallInvocationType::Async, true)
            .await
    }

    /// Start an asynchronous map call over multiple tuple-style argument payloads.
    pub async fn spawn_starmap<Args, I>(
        &self,
        client: &mut ModalClient,
        inputs: I,
    ) -> Result<FunctionCall>
    where
        Args: Serialize,
        I: IntoIterator<Item = Args>,
    {
        self.invoke_map_star(client, inputs, api::FunctionCallInvocationType::Async, true)
            .await
    }

    async fn invoke_unary<Args, Kwargs>(
        &self,
        client: &mut ModalClient,
        args: Args,
        kwargs: Kwargs,
        invocation_type: api::FunctionCallInvocationType,
    ) -> Result<FunctionCall>
    where
        Args: Serialize,
        Kwargs: Serialize,
    {
        // Webhook functions must be invoked via their web URL.
        if let Some(meta) = self.handle_metadata.as_ref()
            && !meta.web_url.is_empty()
        {
            return Err(Error::Invalid(format!(
                "function '{}' is a webhook and cannot be invoked via .remote()/.spawn(); call {} instead",
                self.name, meta.web_url
            )));
        }

        // Prefer CBOR for non-Python clients when supported; fall back to Pickle.
        let data_format = preferred_input_format(self.handle_metadata.as_ref());
        let packed = encode_invocation_payload(args, kwargs, data_format)?;

        let (function_id, method_name) = invocation_target(self.handle_metadata.as_ref(), &self.id);

        let input = build_function_input(
            client,
            self.handle_metadata.as_ref(),
            packed,
            data_format,
            method_name,
        )
        .await?;

        let function_id_for_finish = function_id.clone();

        let response = client
            .inner_mut()
            .function_map(api::FunctionMapRequest {
                function_id,
                parent_input_id: String::new(),
                return_exceptions: false,
                function_call_type: api::FunctionCallType::Unary as i32,
                pipelined_inputs: vec![api::FunctionPutInputsItem {
                    idx: 0,
                    input: Some(input),
                    r2_failed: false,
                    r2_throughput_bytes_s: 0,
                }],
                function_call_invocation_type: invocation_type as i32,
                from_spawn_map: false,
            })
            .await?
            .into_inner();

        // Signal that we've sent all inputs.
        //
        // libmodal Go/JS call `FunctionFinishInputs` after starting a FunctionMap invocation.
        // Some older server paths may not require this for unary calls; tolerate "not
        // supported" style errors and continue.
        if let Err(status) = client
            .inner_mut()
            .function_finish_inputs(api::FunctionFinishInputsRequest {
                function_id: function_id_for_finish,
                function_call_id: response.function_call_id.clone(),
                num_inputs: 1,
            })
            .await
        {
            match status.code() {
                tonic::Code::Unimplemented | tonic::Code::InvalidArgument => {}
                _ => return Err(status.into()),
            }
        }

        Ok(FunctionCall::new(response.function_call_id, 1))
    }

    async fn invoke_map_single_arg<Arg, I>(
        &self,
        client: &mut ModalClient,
        inputs: I,
        invocation_type: api::FunctionCallInvocationType,
        from_spawn_map: bool,
    ) -> Result<FunctionCall>
    where
        Arg: Serialize,
        I: IntoIterator<Item = Arg>,
    {
        let data_format = preferred_input_format(self.handle_metadata.as_ref());
        let packed_inputs = inputs
            .into_iter()
            .map(|arg| encode_invocation_payload((arg,), HashMap::<String, ()>::new(), data_format))
            .collect::<Result<Vec<_>>>()?;

        self.invoke_map_packed(
            client,
            packed_inputs,
            data_format,
            invocation_type,
            from_spawn_map,
        )
        .await
    }

    async fn invoke_map_star<Args, I>(
        &self,
        client: &mut ModalClient,
        inputs: I,
        invocation_type: api::FunctionCallInvocationType,
        from_spawn_map: bool,
    ) -> Result<FunctionCall>
    where
        Args: Serialize,
        I: IntoIterator<Item = Args>,
    {
        let data_format = preferred_input_format(self.handle_metadata.as_ref());
        let packed_inputs = inputs
            .into_iter()
            .map(|args| encode_invocation_payload(args, HashMap::<String, ()>::new(), data_format))
            .collect::<Result<Vec<_>>>()?;

        self.invoke_map_packed(
            client,
            packed_inputs,
            data_format,
            invocation_type,
            from_spawn_map,
        )
        .await
    }

    async fn invoke_map_packed(
        &self,
        client: &mut ModalClient,
        packed_inputs: Vec<Vec<u8>>,
        data_format: DataFormat,
        invocation_type: api::FunctionCallInvocationType,
        from_spawn_map: bool,
    ) -> Result<FunctionCall> {
        if packed_inputs.is_empty() {
            return Err(Error::Invalid(
                "map invocation requires at least one input".to_string(),
            ));
        }

        if let Some(meta) = self.handle_metadata.as_ref()
            && !meta.web_url.is_empty()
        {
            return Err(Error::Invalid(format!(
                "function '{}' is a webhook and cannot be invoked via map/starmap; call {} instead",
                self.name, meta.web_url
            )));
        }

        let (function_id, method_name) = invocation_target(self.handle_metadata.as_ref(), &self.id);
        let function_id_for_finish = function_id.clone();
        let num_inputs = packed_inputs.len();
        let num_inputs_i32 = i32::try_from(num_inputs).map_err(|_| {
            Error::Invalid("map invocation has too many inputs for i32 indexing".to_string())
        })?;
        let num_inputs_u32 = u32::try_from(num_inputs).map_err(|_| {
            Error::Invalid("map invocation has too many inputs for u32 counting".to_string())
        })?;

        let mut put_items = Vec::with_capacity(num_inputs);
        for (idx, packed) in packed_inputs.into_iter().enumerate() {
            let idx = i32::try_from(idx)
                .map_err(|_| Error::Invalid("map input index overflow".to_string()))?;
            let input = build_function_input(
                client,
                self.handle_metadata.as_ref(),
                packed,
                data_format,
                method_name.clone(),
            )
            .await?;
            put_items.push(api::FunctionPutInputsItem {
                idx,
                input: Some(input),
                r2_failed: false,
                r2_throughput_bytes_s: 0,
            });
        }

        let first_batch_len = put_items.len().min(MAX_MAP_PIPELINED_INPUTS);
        let remaining_inputs = put_items.split_off(first_batch_len);
        let response = client
            .inner_mut()
            .function_map(api::FunctionMapRequest {
                function_id: function_id.clone(),
                parent_input_id: String::new(),
                return_exceptions: false,
                function_call_type: api::FunctionCallType::Unary as i32,
                pipelined_inputs: put_items,
                function_call_invocation_type: invocation_type as i32,
                from_spawn_map,
            })
            .await?
            .into_inner();

        if !remaining_inputs.is_empty() {
            client
                .inner_mut()
                .function_put_inputs(api::FunctionPutInputsRequest {
                    function_id: function_id.clone(),
                    function_call_id: response.function_call_id.clone(),
                    inputs: remaining_inputs,
                })
                .await?;
        }

        if let Err(status) = client
            .inner_mut()
            .function_finish_inputs(api::FunctionFinishInputsRequest {
                function_id: function_id_for_finish,
                function_call_id: response.function_call_id.clone(),
                num_inputs: num_inputs_u32,
            })
            .await
        {
            match status.code() {
                tonic::Code::Unimplemented | tonic::Code::InvalidArgument => {}
                _ => return Err(status.into()),
            }
        }

        Ok(FunctionCall::new(response.function_call_id, num_inputs_i32))
    }
}

const DEFAULT_MAX_INLINE_ARGS_BYTES: usize = 2 * 1024 * 1024; // 2MiB (matches JS default)
const MAX_MAP_PIPELINED_INPUTS: usize = 64;

fn encode_invocation_payload<Args, Kwargs>(
    args: Args,
    kwargs: Kwargs,
    data_format: DataFormat,
) -> Result<Vec<u8>>
where
    Args: Serialize,
    Kwargs: Serialize,
{
    match data_format {
        DataFormat::Cbor => cbor::encode(&(args, kwargs)),
        _ => pickle::encode(&(args, kwargs)),
    }
}

fn preferred_input_format(meta: Option<&api::FunctionHandleMetadata>) -> DataFormat {
    if let Some(meta) = meta {
        if meta
            .supported_input_formats
            .contains(&(DataFormat::Cbor as i32))
        {
            return DataFormat::Cbor;
        }
        if meta
            .supported_input_formats
            .contains(&(DataFormat::Pickle as i32))
        {
            return DataFormat::Pickle;
        }
    }

    // If the server didn't advertise formats, fall back to Pickle for
    // backwards-compatibility with older deployments.
    DataFormat::Pickle
}

fn invocation_target(
    meta: Option<&api::FunctionHandleMetadata>,
    default_function_id: &str,
) -> (String, Option<String>) {
    if let Some(meta) = meta {
        let function_id = if !meta.use_function_id.is_empty() {
            meta.use_function_id.clone()
        } else {
            default_function_id.to_string()
        };

        let method_name = if !meta.use_method_name.is_empty() {
            Some(meta.use_method_name.clone())
        } else {
            None
        };

        return (function_id, method_name);
    }

    (default_function_id.to_string(), None)
}

async fn build_function_input(
    client: &mut ModalClient,
    meta: Option<&api::FunctionHandleMetadata>,
    packed: Vec<u8>,
    data_format: DataFormat,
    method_name: Option<String>,
) -> Result<FunctionInput> {
    let max_inline_bytes = meta
        .and_then(|m| m.max_object_size_bytes)
        .and_then(|v| usize::try_from(v).ok())
        .filter(|&v| v > 0)
        .unwrap_or(DEFAULT_MAX_INLINE_ARGS_BYTES);

    let args_oneof = if packed.len() > max_inline_bytes {
        let blob_id = upload_blob(client, &packed).await?;
        Some(api::function_input::ArgsOneof::ArgsBlobId(blob_id))
    } else {
        Some(api::function_input::ArgsOneof::Args(packed))
    };

    Ok(FunctionInput {
        args_oneof,
        final_input: true,
        data_format: data_format as i32,
        method_name,
    })
}

/// Handle to a spawned Modal function call.
#[derive(Debug, Clone)]
pub struct FunctionCall {
    id: String,
    num_inputs: i32,
    last_entry_id: Option<String>,
}

impl FunctionCall {
    pub(crate) fn new(id: impl Into<String>, num_inputs: i32) -> Self {
        Self {
            id: id.into(),
            num_inputs,
            last_entry_id: None,
        }
    }

    /// Look up a function call by its id (e.g. "fc-...").
    pub async fn from_id(client: &mut ModalClient, function_call_id: &str) -> Result<Self> {
        let response = client
            .inner_mut()
            .function_call_from_id(FunctionCallFromIdRequest {
                function_call_id: function_call_id.to_string(),
            })
            .await?
            .into_inner();

        Ok(Self {
            id: function_call_id.to_string(),
            num_inputs: response.num_inputs,
            last_entry_id: None,
        })
    }

    /// The function call id.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The number of inputs in this call (1 for unary `.spawn()`).
    pub fn num_inputs(&self) -> i32 {
        self.num_inputs
    }

    /// Poll for an output without blocking.
    ///
    /// Returns `Ok(None)` if the output is not ready.
    ///
    /// This method *consumes* the output when available (it is equivalent to `get(timeout=0)` in
    /// other Modal SDKs).
    pub async fn poll<Ret>(&mut self, client: &mut ModalClient) -> Result<Option<Ret>>
    where
        Ret: DeserializeOwned,
    {
        self.try_get_once::<Ret>(client, 0.0, 0).await
    }

    /// Get an output, optionally waiting up to `timeout`.
    ///
    /// - If `timeout` is `None`, waits indefinitely.
    /// - If `timeout` is `Some(d)`, waits up to `d` and returns an error if the output is not
    ///   available.
    ///
    /// `index` is the output index (0 for unary calls).
    pub async fn get<Ret>(
        &mut self,
        client: &mut ModalClient,
        timeout: Option<Duration>,
        index: i32,
    ) -> Result<Ret>
    where
        Ret: DeserializeOwned,
    {
        let deadline = timeout.map(|d| tokio::time::Instant::now() + d);

        loop {
            let request_timeout_secs = match deadline {
                None => 55.0,
                Some(dl) => {
                    let now = tokio::time::Instant::now();
                    if now >= dl {
                        0.0
                    } else {
                        let remaining = dl - now;
                        remaining.as_secs_f32().min(55.0)
                    }
                }
            };

            if let Some(value) = self
                .try_get_once::<Ret>(client, request_timeout_secs, index)
                .await?
            {
                return Ok(value);
            }

            if let Some(dl) = deadline
                && tokio::time::Instant::now() >= dl
            {
                return Err(Error::Remote(format!(
                    "function call {} output {} not ready before timeout",
                    self.id, index
                )));
            }

            // If the server returned quickly (timeout=0 or short), yield to avoid a tight loop.
            if request_timeout_secs == 0.0 {
                tokio::task::yield_now().await;
            }
        }
    }

    /// Poll for the next available map output without blocking.
    ///
    /// For unary calls this returns the single output as index 0.
    pub async fn poll_next<Ret>(
        &mut self,
        client: &mut ModalClient,
    ) -> Result<Option<FunctionMapOutput<Ret>>>
    where
        Ret: DeserializeOwned,
    {
        self.try_get_next_map_output(client, 0.0).await
    }

    /// Wait for the next available map output.
    ///
    /// - If `timeout` is `None`, waits indefinitely.
    /// - If `timeout` is `Some(d)`, waits up to `d`.
    pub async fn next_output<Ret>(
        &mut self,
        client: &mut ModalClient,
        timeout: Option<Duration>,
    ) -> Result<FunctionMapOutput<Ret>>
    where
        Ret: DeserializeOwned,
    {
        let deadline = timeout.map(|d| tokio::time::Instant::now() + d);

        loop {
            let request_timeout_secs = match deadline {
                None => 55.0,
                Some(dl) => {
                    let now = tokio::time::Instant::now();
                    if now >= dl {
                        0.0
                    } else {
                        (dl - now).as_secs_f32().min(55.0)
                    }
                }
            };

            if let Some(output) = self
                .try_get_next_map_output(client, request_timeout_secs)
                .await?
            {
                return Ok(output);
            }

            if let Some(dl) = deadline
                && tokio::time::Instant::now() >= dl
            {
                return Err(Error::Remote(format!(
                    "function call {} has no additional outputs before timeout",
                    self.id
                )));
            }

            if request_timeout_secs == 0.0 {
                tokio::task::yield_now().await;
            }
        }
    }

    /// Retrieve all outputs in completion order.
    pub async fn get_all_unordered<Ret>(
        &mut self,
        client: &mut ModalClient,
        per_output_timeout: Option<Duration>,
    ) -> Result<Vec<FunctionMapOutput<Ret>>>
    where
        Ret: DeserializeOwned,
    {
        self.collect_map_outputs(client, per_output_timeout).await
    }

    /// Retrieve all outputs sorted by input index.
    pub async fn get_all_ordered<Ret>(
        &mut self,
        client: &mut ModalClient,
        per_output_timeout: Option<Duration>,
    ) -> Result<Vec<Ret>>
    where
        Ret: DeserializeOwned,
    {
        let mut outputs = self.collect_map_outputs(client, per_output_timeout).await?;
        outputs.sort_by_key(|output| output.index);
        Ok(outputs.into_iter().map(|output| output.value).collect())
    }

    /// Cancel a running function call.
    pub async fn cancel(&self, client: &mut ModalClient, terminate_containers: bool) -> Result<()> {
        client
            .inner_mut()
            .function_call_cancel(FunctionCallCancelRequest {
                function_id: None,
                function_call_id: self.id.clone(),
                terminate_containers,
            })
            .await?;
        Ok(())
    }

    /// Retrieve the server-side call graph for this function call.
    pub async fn call_graph(&self, client: &mut ModalClient) -> Result<FunctionCallGraph> {
        let response = client
            .inner_mut()
            .function_get_call_graph(FunctionGetCallGraphRequest {
                function_call_id: self.id.clone(),
            })
            .await?
            .into_inner();

        Ok(function_call_graph_from_response(response))
    }

    async fn try_get_once<Ret>(
        &mut self,
        client: &mut ModalClient,
        timeout_secs: f32,
        index: i32,
    ) -> Result<Option<Ret>>
    where
        Ret: DeserializeOwned,
    {
        let requested_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();

        let response = client
            .inner_mut()
            .function_get_outputs(FunctionGetOutputsRequest {
                function_call_id: self.id.clone(),
                max_values: 1,
                timeout: timeout_secs,
                last_entry_id: self
                    .last_entry_id
                    .clone()
                    .unwrap_or_else(|| "0-0".to_string()),
                clear_on_success: true,
                requested_at,
                input_jwts: Vec::new(),
                start_idx: None,
                end_idx: None,
            })
            .await?
            .into_inner();

        if !response.last_entry_id.is_empty() {
            self.last_entry_id = Some(response.last_entry_id);
        }

        let Some(output) = response.outputs.into_iter().find(|item| item.idx == index) else {
            return Ok(None);
        };

        let decoded = decode_output_item(client, &output).await?;
        Ok(Some(decoded))
    }

    async fn try_get_next_map_output<Ret>(
        &mut self,
        client: &mut ModalClient,
        timeout_secs: f32,
    ) -> Result<Option<FunctionMapOutput<Ret>>>
    where
        Ret: DeserializeOwned,
    {
        let requested_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();

        let response = client
            .inner_mut()
            .function_get_outputs(FunctionGetOutputsRequest {
                function_call_id: self.id.clone(),
                max_values: 1,
                timeout: timeout_secs,
                last_entry_id: self
                    .last_entry_id
                    .clone()
                    .unwrap_or_else(|| "0-0".to_string()),
                clear_on_success: false,
                requested_at,
                input_jwts: Vec::new(),
                start_idx: None,
                end_idx: None,
            })
            .await?
            .into_inner();

        if !response.last_entry_id.is_empty() {
            self.last_entry_id = Some(response.last_entry_id);
        }

        let Some(output) = response.outputs.into_iter().next() else {
            return Ok(None);
        };

        let value = decode_output_item(client, &output).await?;
        Ok(Some(FunctionMapOutput {
            index: output.idx,
            input_id: optional_non_empty(output.input_id),
            task_id: optional_non_empty(output.task_id),
            retry_count: output.retry_count,
            value,
        }))
    }

    async fn collect_map_outputs<Ret>(
        &mut self,
        client: &mut ModalClient,
        per_output_timeout: Option<Duration>,
    ) -> Result<Vec<FunctionMapOutput<Ret>>>
    where
        Ret: DeserializeOwned,
    {
        let target_count = usize::try_from(self.num_inputs).map_err(|_| {
            Error::Invalid("function call reports a negative input count".to_string())
        })?;
        let end_idx = i32::try_from(target_count)
            .map_err(|_| Error::Invalid("function call has too many map inputs".to_string()))?;

        let deadline = per_output_timeout.map(|timeout| {
            tokio::time::Instant::now() + timeout.saturating_mul(target_count as u32)
        });

        let mut seen = HashMap::<i32, FunctionMapOutput<Ret>>::with_capacity(target_count);
        while seen.len() < target_count {
            let request_timeout_secs = match deadline {
                None => 55.0,
                Some(dl) => {
                    let now = tokio::time::Instant::now();
                    if now >= dl {
                        0.0
                    } else {
                        (dl - now).as_secs_f32().min(55.0)
                    }
                }
            };

            let requested_at = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs_f64();
            let response = client
                .inner_mut()
                .function_get_outputs(FunctionGetOutputsRequest {
                    function_call_id: self.id.clone(),
                    max_values: end_idx,
                    timeout: request_timeout_secs,
                    last_entry_id: self
                        .last_entry_id
                        .clone()
                        .unwrap_or_else(|| "0-0".to_string()),
                    clear_on_success: false,
                    requested_at,
                    input_jwts: Vec::new(),
                    start_idx: Some(0),
                    end_idx: Some(end_idx),
                })
                .await?
                .into_inner();

            if !response.last_entry_id.is_empty() {
                self.last_entry_id = Some(response.last_entry_id);
            }

            for output in response.outputs {
                if seen.contains_key(&output.idx) {
                    continue;
                }
                let value = decode_output_item(client, &output).await?;
                seen.insert(
                    output.idx,
                    FunctionMapOutput {
                        index: output.idx,
                        input_id: optional_non_empty(output.input_id),
                        task_id: optional_non_empty(output.task_id),
                        retry_count: output.retry_count,
                        value,
                    },
                );
            }

            if let Some(dl) = deadline
                && tokio::time::Instant::now() >= dl
                && seen.len() < target_count
            {
                return Err(Error::Remote(format!(
                    "function call {} returned {}/{} map outputs before timeout",
                    self.id,
                    seen.len(),
                    target_count
                )));
            }

            if request_timeout_secs == 0.0 && seen.len() < target_count {
                tokio::task::yield_now().await;
            }
        }

        Ok(seen.into_values().collect())
    }
}

/// Namespaced function operations for [`ModalClient`].
pub struct FunctionService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> FunctionService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
    }

    /// Reference a deployed function by name.
    ///
    /// Equivalent to `modal.Function.from_name(app_name, function_name)` in the Python SDK.
    pub async fn from_name(
        &mut self,
        app_name: &str,
        function_name: &str,
        options: FunctionFromNameOptions,
    ) -> Result<Function> {
        if function_name.contains('.') {
            return Err(Error::Invalid(format!(
                "cannot look up class method '{}' via functions().from_name(); use client.classes().from_name(\"{}\", \"{}\", ...).await?.instance(...).await?.method(\"{}\")",
                function_name,
                app_name,
                function_name
                    .split_once('.')
                    .map(|(class_name, _)| class_name)
                    .unwrap_or(function_name),
                function_name
                    .split_once('.')
                    .map(|(_, method_name)| method_name)
                    .unwrap_or(function_name),
            )));
        }

        let environment = options
            .environment_name
            .or_else(|| self.client.environment().map(|s| s.to_string()))
            .unwrap_or_else(|| "main".to_string());

        let response = self
            .client
            .inner_mut()
            .function_get(FunctionGetRequest {
                app_name: app_name.to_string(),
                object_tag: function_name.to_string(),
                environment_name: environment.clone(),
            })
            .await?
            .into_inner();

        Ok(Function::new(
            response.function_id,
            app_name,
            function_name,
            environment,
            response.handle_metadata,
        ))
    }

    /// Precreate function metadata for subsequent create/publish operations.
    pub async fn precreate(
        &mut self,
        spec: FunctionPrecreateSpec,
    ) -> Result<FunctionPrecreateResult> {
        let response = self
            .client
            .inner_mut()
            .function_precreate(spec.to_request()?)
            .await?
            .into_inner();
        FunctionPrecreateResult::from_proto(response)
    }

    /// Create or update a function definition using typed authoring payloads.
    pub async fn create(&mut self, spec: FunctionCreateSpec) -> Result<FunctionCreateResult> {
        let response = self
            .client
            .inner_mut()
            .function_create(spec.to_request()?)
            .await?
            .into_inner();
        FunctionCreateResult::from_proto(response)
    }

    /// Deploy a prepared function artifact and return an invocable function handle.
    pub async fn deploy_prepared(
        &mut self,
        spec: PreparedFunctionDeploymentSpec,
    ) -> Result<PreparedFunctionDeploymentResult> {
        let environment = prepared_function_environment(self.client.environment(), &spec);
        let app_name = required_prepared_function_string("app_name", &spec.app_name)?;
        let app = {
            let mut apps = AppService::new(self.client);
            apps.from_name(&app_name, &environment, AppOptions::create_if_missing())
                .await?
        };

        let plan = prepared_function_deployment_plan(&app, spec)?;
        let precreate = self.precreate(plan.precreate).await?;
        let create = self.create(plan.create).await?;
        let mut release_plan = plan.release;
        attach_created_function_id(&mut release_plan, &plan.function_tag, &create.function_id);
        let release = match release_plan {
            PreparedFunctionReleasePlan::Publish(options) => {
                let mut publish_options = *options;
                publish_options
                    .function_ids
                    .insert(plan.function_tag.clone(), create.function_id.clone());

                let definition_id = prepared_function_definition_id(&precreate, &create)?;
                publish_options
                    .definition_ids
                    .insert(create.function_id.clone(), definition_id);

                let result = {
                    let mut apps = AppService::new(self.client);
                    apps.publish(&app, publish_options).await?
                };
                PreparedFunctionReleaseResult::Publish(result)
            }
            PreparedFunctionReleasePlan::Deploy {
                set_objects,
                deploy,
            } => {
                {
                    let mut apps = AppService::new(self.client);
                    apps.set_objects(&app, set_objects).await?;
                }
                let result = {
                    let mut apps = AppService::new(self.client);
                    apps.deploy(&app, *deploy).await?
                };
                PreparedFunctionReleaseResult::Deploy(result)
            }
        };

        let function = self
            .from_name(
                &app.name,
                &plan.function_tag,
                FunctionFromNameOptions::default().with_environment_name(app.environment.clone()),
            )
            .await?;

        Ok(PreparedFunctionDeploymentResult {
            app,
            function,
            handle_info: create.handle_info,
            create_warnings: create.warnings,
            release,
        })
    }

    /// Create or update a class object from existing method function ids.
    pub async fn create_class(&mut self, spec: ClassCreateSpec) -> Result<ClassCreateResult> {
        let response = self
            .client
            .inner_mut()
            .class_create(spec.to_request()?)
            .await?
            .into_inner();
        Ok(ClassCreateResult::from_proto(response))
    }
}

#[derive(Debug, Clone)]
enum PreparedFunctionReleasePlan {
    Publish(Box<AppPublishOptions>),
    Deploy {
        set_objects: AppSetObjectsOptions,
        deploy: Box<AppDeployOptions>,
    },
}

#[derive(Debug, Clone)]
struct PreparedFunctionDeploymentPlan {
    function_tag: String,
    precreate: FunctionPrecreateSpec,
    create: FunctionCreateSpec,
    release: PreparedFunctionReleasePlan,
}

fn prepared_function_environment(
    client_environment: Option<&str>,
    spec: &PreparedFunctionDeploymentSpec,
) -> String {
    spec.environment_name
        .clone()
        .or_else(|| client_environment.map(str::to_string))
        .unwrap_or_else(|| "main".to_string())
}

fn prepared_function_deployment_plan(
    app: &App,
    spec: PreparedFunctionDeploymentSpec,
) -> Result<PreparedFunctionDeploymentPlan> {
    let function_tag = required_prepared_function_string("function_tag", &spec.function_tag)?;
    let existing_function_id =
        optional_prepared_function_string("existing_function_id", spec.existing_function_id)?;
    let precreate = spec.definition.to_precreate_spec(
        app.id.clone(),
        function_tag.clone(),
        existing_function_id.as_deref(),
    );

    let create = if let Some(existing_function_id) = existing_function_id.as_deref() {
        FunctionCreateSpec::new(app.id.clone(), spec.definition)
            .with_existing_function_id(existing_function_id.to_string())
            .with_app_name(app.name.clone())
    } else {
        FunctionCreateSpec::new(app.id.clone(), spec.definition).with_app_name(app.name.clone())
    };

    let release = prepared_function_release_plan(&app.name, &function_tag, spec.release)?;

    Ok(PreparedFunctionDeploymentPlan {
        function_tag,
        precreate,
        create,
        release,
    })
}

fn prepared_function_release_plan(
    app_name: &str,
    function_tag: &str,
    release: PreparedFunctionReleaseMode,
) -> Result<PreparedFunctionReleasePlan> {
    match release {
        PreparedFunctionReleaseMode::Publish(options) => {
            let mut options = *options;
            if options.name.trim().is_empty() {
                options.name = app_name.to_string();
            }
            if matches!(options.app_state, api::AppState::Unspecified) {
                options.app_state = api::AppState::Deployed;
            }
            Ok(PreparedFunctionReleasePlan::Publish(Box::new(options)))
        }
        PreparedFunctionReleaseMode::Deploy(options) => {
            let mut deploy = *options;
            if deploy.name.trim().is_empty() {
                deploy.name = app_name.to_string();
            }

            let mut indexed_object_ids = HashMap::new();
            indexed_object_ids.insert(function_tag.to_string(), String::new());

            Ok(PreparedFunctionReleasePlan::Deploy {
                set_objects: AppSetObjectsOptions::default()
                    .with_indexed_object_ids(indexed_object_ids),
                deploy: Box::new(deploy),
            })
        }
    }
}

fn attach_created_function_id(
    release: &mut PreparedFunctionReleasePlan,
    function_tag: &str,
    function_id: &str,
) {
    if let PreparedFunctionReleasePlan::Deploy { set_objects, .. } = release {
        set_objects
            .indexed_object_ids
            .insert(function_tag.to_string(), function_id.to_string());
    }
}

fn prepared_function_definition_id(
    precreate: &FunctionPrecreateResult,
    create: &FunctionCreateResult,
) -> Result<String> {
    create
        .handle_info
        .as_ref()
        .and_then(|info| info.definition_id.clone())
        .or_else(|| {
            precreate
                .handle_info
                .as_ref()
                .and_then(|info| info.definition_id.clone())
        })
        .ok_or_else(|| {
            Error::Remote(
                "prepared function publish requires a definition_id in handle metadata".to_string(),
            )
        })
}

fn required_prepared_function_string(label: &str, value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(Error::Invalid(format!("{label} cannot be empty")));
    }
    Ok(trimmed.to_string())
}

fn optional_prepared_function_string(label: &str, value: Option<String>) -> Result<Option<String>> {
    value
        .map(|value| required_prepared_function_string(label, &value))
        .transpose()
}

fn function_current_stats_from_proto(stats: &api::FunctionStats) -> FunctionCurrentStats {
    FunctionCurrentStats {
        backlog: stats.backlog,
        num_total_tasks: stats.num_total_tasks,
    }
}

fn function_update_scheduling_request(
    function_id: &str,
    params: FunctionSchedulingParams,
) -> api::FunctionUpdateSchedulingParamsRequest {
    api::FunctionUpdateSchedulingParamsRequest {
        function_id: function_id.to_string(),
        warm_pool_size_override: 0,
        settings: Some(api::AutoscalerSettings {
            min_containers: params.min_containers,
            max_containers: params.max_containers,
            buffer_containers: params.buffer_containers,
            scaleup_window: None,
            scaledown_window: params.scaledown_window_secs,
        }),
    }
}

fn function_call_graph_from_response(
    response: api::FunctionGetCallGraphResponse,
) -> FunctionCallGraph {
    FunctionCallGraph {
        inputs: response
            .inputs
            .into_iter()
            .map(|input| FunctionCallGraphInput {
                input_id: input.input_id,
                status: function_call_graph_status_from_proto(input.status),
                function_call_id: optional_non_empty(input.function_call_id),
                task_id: optional_non_empty(input.task_id),
            })
            .collect(),
        function_calls: response
            .function_calls
            .into_iter()
            .map(|call| FunctionCallGraphCall {
                function_call_id: call.function_call_id,
                parent_input_id: optional_non_empty(call.parent_input_id),
                function_name: optional_non_empty(call.function_name),
                module_name: optional_non_empty(call.module_name),
            })
            .collect(),
    }
}

fn function_call_graph_status_from_proto(status: i32) -> FunctionCallGraphStatus {
    match api::generic_result::GenericStatus::try_from(status)
        .unwrap_or(api::generic_result::GenericStatus::Unspecified)
    {
        api::generic_result::GenericStatus::Unspecified => FunctionCallGraphStatus::Unspecified,
        api::generic_result::GenericStatus::Success => FunctionCallGraphStatus::Success,
        api::generic_result::GenericStatus::Failure => FunctionCallGraphStatus::Failure,
        api::generic_result::GenericStatus::Terminated => FunctionCallGraphStatus::Terminated,
        api::generic_result::GenericStatus::Timeout => FunctionCallGraphStatus::Timeout,
        api::generic_result::GenericStatus::InitFailure => FunctionCallGraphStatus::InitFailure,
        api::generic_result::GenericStatus::InternalFailure => {
            FunctionCallGraphStatus::InternalFailure
        }
        api::generic_result::GenericStatus::IdleTimeout => FunctionCallGraphStatus::IdleTimeout,
    }
}

fn optional_non_empty(value: String) -> Option<String> {
    if value.is_empty() { None } else { Some(value) }
}

async fn decode_output_item<Ret>(
    client: &mut ModalClient,
    output: &FunctionGetOutputsItem,
) -> Result<Ret>
where
    Ret: DeserializeOwned,
{
    let data_format = DataFormat::try_from(output.data_format).unwrap_or(DataFormat::Pickle);

    let Some(result) = output.result.as_ref() else {
        return Err(Error::Remote("missing function output result".to_string()));
    };

    let status = api::generic_result::GenericStatus::try_from(result.status)
        .unwrap_or(api::generic_result::GenericStatus::Unspecified);
    if status != api::generic_result::GenericStatus::Success {
        let mut msg = String::new();
        if !result.exception.is_empty() {
            msg.push_str(&result.exception);
        } else {
            msg.push_str(&format!("function call failed with status {:?}", status));
        }
        if !result.traceback.is_empty() {
            msg.push('\n');
            msg.push_str(&result.traceback);
        }
        return Err(Error::Remote(msg));
    }

    let data = read_generic_result_data(client, result).await?;
    decode_output_data(&data, data_format)
}

fn decode_output_data<Ret>(data: &[u8], data_format: DataFormat) -> Result<Ret>
where
    Ret: DeserializeOwned,
{
    match data_format {
        DataFormat::Pickle => pickle::decode(data),
        DataFormat::Cbor => cbor::decode(data),
        other => Err(Error::Invalid(format!(
            "unsupported function output data format: {:?}",
            other
        ))),
    }
}

async fn read_generic_result_data(
    client: &mut ModalClient,
    result: &api::GenericResult,
) -> Result<Vec<u8>> {
    match result.data_oneof.as_ref() {
        Some(api::generic_result::DataOneof::Data(data)) => Ok(data.clone()),
        Some(api::generic_result::DataOneof::DataBlobId(blob_id)) => {
            download_blob(client, blob_id).await
        }
        None => Err(Error::Remote("missing result data".to_string())),
    }
}

async fn upload_blob(client: &mut ModalClient, data: &[u8]) -> Result<String> {
    // Modal's blob API requires content hashes. The proto specifies SHA-256 in base64.
    // `content_md5` is also available in the proto; we currently leave it empty.
    // If the backend starts requiring MD5 for uploads, consider adding an MD5
    // implementation and populating it here.
    let sha256_digest = Sha256::digest(data);
    let sha256_b64 = base64::engine::general_purpose::STANDARD.encode(sha256_digest);

    let response = client
        .inner_mut()
        .blob_create(BlobCreateRequest {
            content_md5: String::new(),
            content_sha256_base64: sha256_b64,
            content_length: data.len() as i64,
        })
        .await?
        .into_inner();

    let blob_id = response.blob_id.clone();

    match response.upload_type_oneof {
        Some(api::blob_create_response::UploadTypeOneof::UploadUrl(url)) => {
            let http = reqwest::Client::new();
            let resp = http
                .put(url)
                .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
                .body(data.to_vec())
                .send()
                .await
                .map_err(|err| Error::Remote(format!("blob upload failed: {}", err)))?;
            if !resp.status().is_success() {
                return Err(Error::Remote(format!(
                    "blob upload failed with status {}",
                    resp.status()
                )));
            }
        }
        Some(api::blob_create_response::UploadTypeOneof::Multipart(_)) => {
            return Err(Error::Invalid(
                "multipart blob uploads are not yet supported".to_string(),
            ));
        }
        None => {
            return Err(Error::Remote(
                "blob_create response missing upload URL".to_string(),
            ));
        }
    }

    Ok(blob_id)
}

async fn download_blob(client: &mut ModalClient, blob_id: &str) -> Result<Vec<u8>> {
    let response = client
        .inner_mut()
        .blob_get(BlobGetRequest {
            blob_id: blob_id.to_string(),
        })
        .await?
        .into_inner();

    let url = response.download_url;
    let http = reqwest::Client::new();
    let resp = http
        .get(url)
        .send()
        .await
        .map_err(|err| Error::Remote(format!("blob download failed: {}", err)))?;
    if !resp.status().is_success() {
        return Err(Error::Remote(format!(
            "blob download failed with status {}",
            resp.status()
        )));
    }
    let body = resp
        .bytes()
        .await
        .map_err(|err| Error::Remote(format!("blob download failed: {}", err)))?;
    Ok(body.to_vec())
}

#[cfg(test)]
mod tests {
    use super::{
        FunctionCallGraphStatus, FunctionSchedulingParams, PreparedFunctionDeploymentSpec,
        PreparedFunctionReleasePlan, decode_output_data, encode_invocation_payload,
        function_call_graph_from_response, function_current_stats_from_proto,
        function_update_scheduling_request, preferred_input_format,
        prepared_function_definition_id, prepared_function_deployment_plan,
    };
    use crate::api;
    use crate::app::{App, AppDeployOptions, AppPublishOptions};
    use crate::function_authoring::{
        FunctionCreateResult, FunctionDataFormat, FunctionDefinition, FunctionHandleInfo,
        FunctionPrecreateResult,
    };

    #[test]
    fn current_stats_map_proto_fields() {
        let stats = function_current_stats_from_proto(&api::FunctionStats {
            backlog: 4,
            num_total_tasks: 9,
        });

        assert_eq!(stats.backlog, 4);
        assert_eq!(stats.num_total_tasks, 9);
    }

    #[test]
    fn scheduling_request_maps_autoscaler_fields() {
        let request = function_update_scheduling_request(
            "fu-123",
            FunctionSchedulingParams::default()
                .with_min_containers(1)
                .with_max_containers(5)
                .with_buffer_containers(2)
                .with_scaledown_window_secs(30),
        );

        assert_eq!(request.function_id, "fu-123");
        assert_eq!(request.warm_pool_size_override, 0);
        let settings = request.settings.unwrap();
        assert_eq!(settings.min_containers, Some(1));
        assert_eq!(settings.max_containers, Some(5));
        assert_eq!(settings.buffer_containers, Some(2));
        assert_eq!(settings.scaledown_window, Some(30));
        assert_eq!(settings.scaleup_window, None);
    }

    #[test]
    fn call_graph_response_maps_optional_fields() {
        let graph = function_call_graph_from_response(api::FunctionGetCallGraphResponse {
            inputs: vec![api::InputCallGraphInfo {
                input_id: "in-1".to_string(),
                status: api::generic_result::GenericStatus::Timeout as i32,
                function_call_id: String::new(),
                task_id: "ta-1".to_string(),
            }],
            function_calls: vec![api::FunctionCallCallGraphInfo {
                function_call_id: "fc-1".to_string(),
                parent_input_id: "in-1".to_string(),
                function_name: "train".to_string(),
                module_name: String::new(),
            }],
        });

        assert_eq!(graph.inputs.len(), 1);
        assert_eq!(graph.inputs[0].status, FunctionCallGraphStatus::Timeout);
        assert_eq!(graph.inputs[0].function_call_id, None);
        assert_eq!(graph.inputs[0].task_id.as_deref(), Some("ta-1"));
        assert_eq!(graph.function_calls.len(), 1);
        assert_eq!(graph.function_calls[0].function_call_id, "fc-1");
        assert_eq!(
            graph.function_calls[0].parent_input_id.as_deref(),
            Some("in-1")
        );
        assert_eq!(
            graph.function_calls[0].function_name.as_deref(),
            Some("train")
        );
        assert_eq!(graph.function_calls[0].module_name, None);
    }

    #[test]
    fn preferred_input_format_chooses_cbor_then_pickle() {
        let metadata = api::FunctionHandleMetadata {
            supported_input_formats: vec![
                api::DataFormat::Pickle as i32,
                api::DataFormat::Cbor as i32,
            ],
            ..Default::default()
        };
        assert_eq!(
            preferred_input_format(Some(&metadata)),
            api::DataFormat::Cbor
        );

        let metadata = api::FunctionHandleMetadata {
            supported_input_formats: vec![api::DataFormat::Pickle as i32],
            ..Default::default()
        };
        assert_eq!(
            preferred_input_format(Some(&metadata)),
            api::DataFormat::Pickle
        );
    }

    #[test]
    fn preferred_input_format_defaults_to_pickle() {
        assert_eq!(preferred_input_format(None), api::DataFormat::Pickle);

        let metadata = api::FunctionHandleMetadata {
            supported_input_formats: vec![api::DataFormat::Asgi as i32],
            ..Default::default()
        };
        assert_eq!(
            preferred_input_format(Some(&metadata)),
            api::DataFormat::Pickle
        );
    }

    #[test]
    fn encode_invocation_payload_uses_selected_format() {
        let cbor = encode_invocation_payload(
            (5u32,),
            std::collections::HashMap::<String, ()>::new(),
            api::DataFormat::Cbor,
        )
        .unwrap();
        let decoded_cbor: ((u32,), std::collections::HashMap<String, ()>) =
            crate::cbor::decode(&cbor).unwrap();
        assert_eq!(decoded_cbor.0.0, 5);

        let pickle = encode_invocation_payload(
            (7u32,),
            std::collections::HashMap::<String, ()>::new(),
            api::DataFormat::Pickle,
        )
        .unwrap();
        let decoded_pickle: ((u32,), std::collections::HashMap<String, ()>) =
            crate::pickle::decode(&pickle).unwrap();
        assert_eq!(decoded_pickle.0.0, 7);
    }

    #[test]
    fn decode_output_data_supports_pickle_and_cbor() {
        let pickle_bytes = crate::pickle::encode(&123i64).unwrap();
        let pickle_value: i64 = decode_output_data(&pickle_bytes, api::DataFormat::Pickle).unwrap();
        assert_eq!(pickle_value, 123);

        let cbor_bytes = crate::cbor::encode(&456i64).unwrap();
        let cbor_value: i64 = decode_output_data(&cbor_bytes, api::DataFormat::Cbor).unwrap();
        assert_eq!(cbor_value, 456);
    }

    #[test]
    fn decode_output_data_rejects_unsupported_format() {
        let err = decode_output_data::<i64>(&[1, 2, 3], api::DataFormat::Asgi).unwrap_err();
        assert_eq!(
            err.to_string(),
            "invalid input: unsupported function output data format: Asgi"
        );
    }

    #[test]
    fn deploy_prepared_function_sequences_create_and_publish() {
        let app = App::new("ap-123", "demo-app", "main");
        let definition = FunctionDefinition::new("pkg.worker", "double")
            .with_image_id("im-123")
            .with_function_serialized(vec![1, 2, 3])
            .with_supported_input_formats(vec![FunctionDataFormat::Cbor]);

        let plan = prepared_function_deployment_plan(
            &app,
            PreparedFunctionDeploymentSpec::new("demo-app", "double", definition)
                .with_publish_options(AppPublishOptions::default().with_deployment_tag("stable")),
        )
        .unwrap();

        assert_eq!(plan.precreate.to_request().unwrap().app_id, "ap-123");
        assert_eq!(plan.precreate.to_request().unwrap().function_name, "double");
        assert_eq!(plan.create.to_request().unwrap().app_id, "ap-123");
        match plan.release {
            PreparedFunctionReleasePlan::Publish(options) => {
                assert_eq!(options.name, "demo-app");
                assert_eq!(options.app_state, api::AppState::Deployed);
                assert_eq!(options.deployment_tag.as_deref(), Some("stable"));
            }
            PreparedFunctionReleasePlan::Deploy { .. } => {
                panic!("expected publish release plan");
            }
        }
    }

    #[test]
    fn deploy_prepared_function_rejects_missing_object_tag() {
        let app = App::new("ap-123", "demo-app", "main");
        let definition = FunctionDefinition::new("pkg.worker", "double")
            .with_image_id("im-123")
            .with_function_serialized(vec![1, 2, 3]);

        let err = prepared_function_deployment_plan(
            &app,
            PreparedFunctionDeploymentSpec::new("demo-app", "   ", definition),
        )
        .unwrap_err();

        assert_eq!(
            err.to_string(),
            "invalid input: function_tag cannot be empty"
        );
    }

    #[test]
    fn deploy_prepared_function_routes_set_objects_and_deploy() {
        let app = App::new("ap-123", "demo-app", "main");
        let definition = FunctionDefinition::new("pkg.worker", "double")
            .with_image_id("im-123")
            .with_function_serialized(vec![1, 2, 3]);

        let mut plan = prepared_function_deployment_plan(
            &app,
            PreparedFunctionDeploymentSpec::new("demo-app", "double", definition)
                .with_deploy_options(
                    AppDeployOptions::default().with_visibility(crate::AppDeployVisibility::Public),
                ),
        )
        .unwrap();

        super::attach_created_function_id(&mut plan.release, &plan.function_tag, "fu-123");
        match plan.release {
            PreparedFunctionReleasePlan::Deploy {
                set_objects,
                deploy,
            } => {
                assert_eq!(deploy.name, "demo-app");
                assert_eq!(
                    set_objects
                        .indexed_object_ids
                        .get("double")
                        .map(String::as_str),
                    Some("fu-123")
                );
            }
            PreparedFunctionReleasePlan::Publish(_) => {
                panic!("expected deploy release plan");
            }
        }
    }

    #[test]
    fn deploy_prepared_function_requires_definition_id_for_publish() {
        let err = prepared_function_definition_id(
            &FunctionPrecreateResult {
                function_id: "fu-123".to_string(),
                handle_info: None,
            },
            &FunctionCreateResult {
                function_id: "fu-123".to_string(),
                handle_info: Some(FunctionHandleInfo {
                    definition_id: None,
                    ..FunctionHandleInfo::default()
                }),
                warnings: Vec::new(),
            },
        )
        .unwrap_err();

        assert_eq!(
            err.to_string(),
            "remote error: prepared function publish requires a definition_id in handle metadata"
        );
    }

    #[test]
    fn deploy_prepared_function_prefers_create_definition_id() {
        let definition_id = prepared_function_definition_id(
            &FunctionPrecreateResult {
                function_id: "fu-123".to_string(),
                handle_info: Some(FunctionHandleInfo {
                    definition_id: Some("de-precreate".to_string()),
                    ..FunctionHandleInfo::default()
                }),
            },
            &FunctionCreateResult {
                function_id: "fu-123".to_string(),
                handle_info: Some(FunctionHandleInfo {
                    definition_id: Some("de-create".to_string()),
                    ..FunctionHandleInfo::default()
                }),
                warnings: Vec::new(),
            },
        )
        .unwrap();

        assert_eq!(definition_id, "de-create");
    }
}
