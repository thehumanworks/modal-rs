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

use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use sha2::{Digest, Sha256};

use crate::api::{
    self, BlobCreateRequest, BlobGetRequest, DataFormat, FunctionCallCancelRequest,
    FunctionCallFromIdRequest, FunctionGetOutputsRequest, FunctionGetRequest, FunctionInput,
};
use crate::client::ModalClient;
use crate::error::{Error, Result};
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
        let packed = match data_format {
            DataFormat::Cbor => cbor::encode(&(args, kwargs))?,
            _ => pickle::encode(&(args, kwargs))?,
        };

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
}

const DEFAULT_MAX_INLINE_ARGS_BYTES: usize = 2 * 1024 * 1024; // 2MiB (matches JS default)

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

        let Some(output) = response.outputs.into_iter().find(|o| o.idx == index) else {
            return Ok(None);
        };

        let data_format = DataFormat::try_from(output.data_format).unwrap_or(DataFormat::Pickle);

        let Some(result) = output.result else {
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

        let data = read_generic_result_data(client, &result).await?;
        let decoded: Ret = match data_format {
            DataFormat::Pickle => pickle::decode(&data)?,
            DataFormat::Cbor => cbor::decode(&data)?,
            other => {
                return Err(Error::Invalid(format!(
                    "unsupported function output data format: {:?}",
                    other
                )));
            }
        };
        Ok(Some(decoded))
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
