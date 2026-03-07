//! Modal deployed class (`Cls`) abstraction.
//!
//! This module implements *looking up deployed Modal classes* and turning them
//! into callable [`crate::function::Function`] handles via class instances.

use std::collections::{BTreeMap, HashMap};

use prost::Message;

use crate::api::{
    self, ClassGetRequest, FunctionBindParamsRequest, FunctionHandleMetadata, ParameterType,
};
use crate::client::ModalClient;
use crate::error::{Error, Result};
use crate::function::Function;

/// Options for looking up a deployed class by name.
#[derive(Debug, Clone, Default)]
pub struct ClsFromNameOptions {
    /// Override the Modal environment name.
    ///
    /// If omitted, the client's configured default environment is used, falling back to "main".
    pub environment_name: Option<String>,
}

impl ClsFromNameOptions {
    /// Set the Modal environment name.
    pub fn with_environment_name(mut self, environment_name: impl Into<String>) -> Self {
        self.environment_name = Some(environment_name.into());
        self
    }
}

/// Typed class parameter values supported by the current Rust binding surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClsParameterValue {
    String(String),
    Int(i64),
    Bytes(Vec<u8>),
    Bool(bool),
}

impl From<String> for ClsParameterValue {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

impl From<&str> for ClsParameterValue {
    fn from(value: &str) -> Self {
        Self::String(value.to_string())
    }
}

impl From<i64> for ClsParameterValue {
    fn from(value: i64) -> Self {
        Self::Int(value)
    }
}

impl From<i32> for ClsParameterValue {
    fn from(value: i32) -> Self {
        Self::Int(i64::from(value))
    }
}

impl From<bool> for ClsParameterValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<Vec<u8>> for ClsParameterValue {
    fn from(value: Vec<u8>) -> Self {
        Self::Bytes(value)
    }
}

/// Represents a deployed Modal class.
#[derive(Debug, Clone)]
pub struct Cls {
    id: String,
    app_name: String,
    name: String,
    environment: String,
    service_function_id: String,
    service_function_metadata: FunctionHandleMetadata,
    method_metadata: HashMap<String, FunctionHandleMetadata>,
}

impl Cls {
    fn from_response(
        app_name: &str,
        class_name: &str,
        environment: String,
        response: api::ClassGetResponse,
    ) -> Result<Self> {
        let api::ClassGetResponse {
            class_id,
            handle_metadata,
            ..
        } = response;
        let handle_metadata = handle_metadata
            .ok_or_else(|| Error::Remote("class response missing handle metadata".to_string()))?;

        validate_class_parameter_format(handle_metadata.class_function_metadata.as_ref())?;

        let service_function_id = required_non_empty(
            "class service function id",
            handle_metadata.class_function_id.clone(),
        )?;
        let service_function_metadata = handle_metadata
            .class_function_metadata
            .clone()
            .ok_or_else(|| {
                Error::Remote("class response missing service function metadata".to_string())
            })?;
        let method_metadata = class_method_metadata(&handle_metadata, &service_function_metadata);

        Ok(Self {
            id: required_non_empty("class id", class_id)?,
            app_name: app_name.to_string(),
            name: class_name.to_string(),
            environment,
            service_function_id,
            service_function_metadata,
            method_metadata,
        })
    }

    /// The class object id (e.g. "cs-...").
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The app name this class is deployed under.
    pub fn app_name(&self) -> &str {
        &self.app_name
    }

    /// The class deployment tag/name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The Modal environment name.
    pub fn environment(&self) -> &str {
        &self.environment
    }

    /// Create an instance with the class defaults.
    pub async fn instance(&self, client: &mut ModalClient) -> Result<ClsInstance> {
        self.instance_with_parameters(client, BTreeMap::new()).await
    }

    /// Create an instance, binding class parameters when the deployment declares a schema.
    pub async fn instance_with_parameters(
        &self,
        client: &mut ModalClient,
        parameters: BTreeMap<String, ClsParameterValue>,
    ) -> Result<ClsInstance> {
        let (function_id, method_metadata) =
            if class_requires_binding(&self.service_function_metadata, &parameters) {
                let serialized_params = encode_parameter_set(
                    self.service_function_metadata.class_parameter_info.as_ref(),
                    &parameters,
                )?;
                let response = client
                    .inner_mut()
                    .function_bind_params(function_bind_params_request(
                        &self.service_function_id,
                        serialized_params,
                        &self.environment,
                    ))
                    .await?
                    .into_inner();

                let method_metadata = response
                    .handle_metadata
                    .as_ref()
                    .map(method_metadata_from_service_function)
                    .filter(|metadata| !metadata.is_empty())
                    .unwrap_or_else(|| self.method_metadata.clone());

                (
                    required_non_empty("bound class function id", response.bound_function_id)?,
                    method_metadata,
                )
            } else {
                (
                    self.service_function_id.clone(),
                    self.method_metadata.clone(),
                )
            };

        Ok(class_instance_from_metadata(
            function_id,
            &self.app_name,
            &self.name,
            &self.environment,
            &method_metadata,
        ))
    }
}

/// Represents an instantiated Modal class with its methods bound as Functions.
#[derive(Debug, Clone)]
pub struct ClsInstance {
    function_id: String,
    methods: HashMap<String, Function>,
}

impl ClsInstance {
    fn new(function_id: String, methods: HashMap<String, Function>) -> Self {
        Self {
            function_id,
            methods,
        }
    }

    /// The bound service-function id backing this instance's methods.
    pub fn function_id(&self) -> &str {
        &self.function_id
    }

    /// Retrieve a class method as a callable [`Function`].
    pub fn method(&self, name: &str) -> Result<Function> {
        self.methods.get(name).cloned().ok_or_else(|| {
            Error::Invalid(format!(
                "class instance has no method named '{}'",
                name.trim()
            ))
        })
    }
}

/// Namespaced class operations for [`ModalClient`].
pub struct ClsService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> ClsService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
    }

    /// Reference a deployed class by name.
    pub async fn from_name(
        &mut self,
        app_name: &str,
        class_name: &str,
        options: ClsFromNameOptions,
    ) -> Result<Cls> {
        let environment = options
            .environment_name
            .or_else(|| self.client.environment().map(|value| value.to_string()))
            .unwrap_or_else(|| "main".to_string());

        let response = self
            .client
            .inner_mut()
            .class_get(class_get_request(app_name, class_name, &environment))
            .await?
            .into_inner();

        Cls::from_response(app_name, class_name, environment, response)
    }
}

fn class_get_request(app_name: &str, class_name: &str, environment_name: &str) -> ClassGetRequest {
    ClassGetRequest {
        app_name: app_name.to_string(),
        object_tag: class_name.to_string(),
        environment_name: environment_name.to_string(),
        only_class_function: true,
    }
}

fn function_bind_params_request(
    function_id: &str,
    serialized_params: Vec<u8>,
    environment_name: &str,
) -> FunctionBindParamsRequest {
    FunctionBindParamsRequest {
        function_id: function_id.to_string(),
        serialized_params,
        function_options: None,
        environment_name: environment_name.to_string(),
        auth_secret: String::new(),
    }
}

fn class_requires_binding(
    metadata: &FunctionHandleMetadata,
    parameters: &BTreeMap<String, ClsParameterValue>,
) -> bool {
    if let Some(parameter_info) = metadata.class_parameter_info.as_ref()
        && !parameter_info.schema.is_empty()
    {
        return true;
    }

    !parameters.is_empty()
}

fn validate_class_parameter_format(metadata: Option<&FunctionHandleMetadata>) -> Result<()> {
    let Some(parameter_info) = metadata.and_then(|metadata| metadata.class_parameter_info.as_ref())
    else {
        return Ok(());
    };

    if parameter_info.schema.is_empty() {
        return Ok(());
    }

    let format =
        api::class_parameter_info::ParameterSerializationFormat::try_from(parameter_info.format)
            .unwrap_or(
                api::class_parameter_info::ParameterSerializationFormat::ParamSerializationFormatUnspecified,
            );
    if format
        != api::class_parameter_info::ParameterSerializationFormat::ParamSerializationFormatProto
    {
        return Err(Error::Invalid(format!(
            "class '{}' parameter format is unsupported by modal-rs: {}",
            metadata
                .map(|metadata| metadata.function_name.as_str())
                .unwrap_or(""),
            format.as_str_name()
        )));
    }

    Ok(())
}

fn encode_parameter_set(
    parameter_info: Option<&api::ClassParameterInfo>,
    parameters: &BTreeMap<String, ClsParameterValue>,
) -> Result<Vec<u8>> {
    let Some(parameter_info) = parameter_info else {
        if parameters.is_empty() {
            return Ok(Vec::new());
        }
        return Err(Error::Invalid(format!(
            "class does not accept parameters; unexpected keys: {}",
            parameters.keys().cloned().collect::<Vec<_>>().join(", ")
        )));
    };

    let mut unknown = parameters
        .keys()
        .filter(|key| {
            !parameter_info
                .schema
                .iter()
                .any(|spec| spec.name == key.as_str())
        })
        .cloned()
        .collect::<Vec<_>>();
    if !unknown.is_empty() {
        unknown.sort();
        return Err(Error::Invalid(format!(
            "unknown class parameter(s): {}",
            unknown.join(", ")
        )));
    }

    let mut encoded = parameter_info
        .schema
        .iter()
        .map(|spec| encode_parameter(spec, parameters.get(&spec.name)))
        .collect::<Result<Vec<_>>>()?;
    encoded.sort_by(|left, right| left.name.cmp(&right.name));

    Ok(api::ClassParameterSet {
        parameters: encoded,
    }
    .encode_to_vec())
}

fn encode_parameter(
    spec: &api::ClassParameterSpec,
    value: Option<&ClsParameterValue>,
) -> Result<api::ClassParameterValue> {
    let parameter_type =
        ParameterType::try_from(spec.r#type).unwrap_or(ParameterType::ParamTypeUnspecified);
    let missing = || Error::Invalid(format!("missing required class parameter '{}'", spec.name));
    let mismatch = |expected: &str| {
        Error::Invalid(format!(
            "class parameter '{}' must be {}",
            spec.name, expected
        ))
    };

    let value_oneof = match parameter_type {
        ParameterType::ParamTypeString => {
            let resolved = match (value, spec.default_oneof.as_ref(), spec.has_default) {
                (Some(ClsParameterValue::String(value)), _, _) => value.clone(),
                (Some(_), _, _) => return Err(mismatch("a string")),
                (
                    None,
                    Some(api::class_parameter_spec::DefaultOneof::StringDefault(value)),
                    true,
                ) => value.clone(),
                (None, _, true) => {
                    return Err(Error::Remote(format!(
                        "class parameter '{}' default is not a string",
                        spec.name
                    )));
                }
                (None, _, false) => return Err(missing()),
            };
            Some(api::class_parameter_value::ValueOneof::StringValue(
                resolved,
            ))
        }
        ParameterType::ParamTypeInt => {
            let resolved = match (value, spec.default_oneof.as_ref(), spec.has_default) {
                (Some(ClsParameterValue::Int(value)), _, _) => *value,
                (Some(_), _, _) => return Err(mismatch("an integer")),
                (None, Some(api::class_parameter_spec::DefaultOneof::IntDefault(value)), true) => {
                    *value
                }
                (None, _, true) => {
                    return Err(Error::Remote(format!(
                        "class parameter '{}' default is not an integer",
                        spec.name
                    )));
                }
                (None, _, false) => return Err(missing()),
            };
            Some(api::class_parameter_value::ValueOneof::IntValue(resolved))
        }
        ParameterType::ParamTypeBytes => {
            let resolved = match (value, spec.default_oneof.as_ref(), spec.has_default) {
                (Some(ClsParameterValue::Bytes(value)), _, _) => value.clone(),
                (Some(_), _, _) => return Err(mismatch("bytes")),
                (
                    None,
                    Some(api::class_parameter_spec::DefaultOneof::BytesDefault(value)),
                    true,
                ) => value.clone(),
                (None, _, true) => {
                    return Err(Error::Remote(format!(
                        "class parameter '{}' default is not bytes",
                        spec.name
                    )));
                }
                (None, _, false) => return Err(missing()),
            };
            Some(api::class_parameter_value::ValueOneof::BytesValue(resolved))
        }
        ParameterType::ParamTypeBool => {
            let resolved = match (value, spec.default_oneof.as_ref(), spec.has_default) {
                (Some(ClsParameterValue::Bool(value)), _, _) => *value,
                (Some(_), _, _) => return Err(mismatch("a boolean")),
                (None, Some(api::class_parameter_spec::DefaultOneof::BoolDefault(value)), true) => {
                    *value
                }
                (None, _, true) => {
                    return Err(Error::Remote(format!(
                        "class parameter '{}' default is not a boolean",
                        spec.name
                    )));
                }
                (None, _, false) => return Err(missing()),
            };
            Some(api::class_parameter_value::ValueOneof::BoolValue(resolved))
        }
        other => {
            return Err(Error::Invalid(format!(
                "class parameter '{}' uses unsupported type {}",
                spec.name,
                other.as_str_name()
            )));
        }
    };

    Ok(api::ClassParameterValue {
        name: spec.name.clone(),
        r#type: spec.r#type,
        value_oneof,
    })
}

fn class_method_metadata(
    handle_metadata: &api::ClassHandleMetadata,
    service_function_metadata: &FunctionHandleMetadata,
) -> HashMap<String, FunctionHandleMetadata> {
    let method_metadata = method_metadata_from_service_function(service_function_metadata);
    if !method_metadata.is_empty() {
        return method_metadata;
    }

    handle_metadata
        .methods
        .iter()
        .filter_map(|method| {
            method
                .function_handle_metadata
                .clone()
                .map(|metadata| (method.function_name.clone(), metadata))
        })
        .collect()
}

fn method_metadata_from_service_function(
    service_function_metadata: &FunctionHandleMetadata,
) -> HashMap<String, FunctionHandleMetadata> {
    service_function_metadata.method_handle_metadata.clone()
}

fn class_instance_from_metadata(
    function_id: String,
    app_name: &str,
    class_name: &str,
    environment: &str,
    method_metadata: &HashMap<String, FunctionHandleMetadata>,
) -> ClsInstance {
    let methods = method_metadata
        .iter()
        .map(|(method_name, metadata)| {
            let function_name = if metadata.function_name.is_empty() {
                format!("{}.{}", class_name, method_name)
            } else {
                metadata.function_name.clone()
            };

            (
                method_name.clone(),
                Function::new(
                    function_id.clone(),
                    app_name,
                    function_name,
                    environment,
                    Some(metadata.clone()),
                ),
            )
        })
        .collect();

    ClsInstance::new(function_id, methods)
}

fn required_non_empty(label: &str, value: String) -> Result<String> {
    if value.trim().is_empty() {
        Err(Error::Remote(format!(
            "{label} missing from server response"
        )))
    } else {
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashMap};

    use prost::Message;

    use super::{
        ClsParameterValue, class_get_request, class_instance_from_metadata, encode_parameter_set,
        function_bind_params_request, validate_class_parameter_format,
    };
    use crate::api::{self, FunctionHandleMetadata, ParameterType};

    #[test]
    fn class_get_request_uses_only_class_function_lookup() {
        let request = class_get_request("demo-app", "Model", "main");
        assert_eq!(request.app_name, "demo-app");
        assert_eq!(request.object_tag, "Model");
        assert_eq!(request.environment_name, "main");
        assert!(request.only_class_function);
    }

    #[test]
    fn bind_params_request_sets_environment() {
        let request = function_bind_params_request("fu-123", vec![1, 2, 3], "dev");
        assert_eq!(request.function_id, "fu-123");
        assert_eq!(request.serialized_params, vec![1, 2, 3]);
        assert_eq!(request.environment_name, "dev");
        assert!(request.function_options.is_none());
    }

    #[test]
    fn encode_parameter_set_applies_defaults_and_sorts_names() {
        let parameter_info = api::ClassParameterInfo {
            format:
                api::class_parameter_info::ParameterSerializationFormat::ParamSerializationFormatProto
                    as i32,
            schema: vec![
                api::ClassParameterSpec {
                    name: "beta".to_string(),
                    r#type: ParameterType::ParamTypeInt as i32,
                    has_default: true,
                    default_oneof: Some(api::class_parameter_spec::DefaultOneof::IntDefault(7)),
                    full_type: None,
                },
                api::ClassParameterSpec {
                    name: "alpha".to_string(),
                    r#type: ParameterType::ParamTypeString as i32,
                    has_default: false,
                    default_oneof: None,
                    full_type: None,
                },
            ],
        };

        let mut parameters = BTreeMap::new();
        parameters.insert("alpha".to_string(), ClsParameterValue::from("hello"));

        let encoded = encode_parameter_set(Some(&parameter_info), &parameters).unwrap();
        let decoded = api::ClassParameterSet::decode(encoded.as_slice()).unwrap();

        assert_eq!(decoded.parameters.len(), 2);
        assert_eq!(decoded.parameters[0].name, "alpha");
        assert_eq!(decoded.parameters[1].name, "beta");
        assert_eq!(
            decoded.parameters[0].value_oneof,
            Some(api::class_parameter_value::ValueOneof::StringValue(
                "hello".to_string()
            ))
        );
        assert_eq!(
            decoded.parameters[1].value_oneof,
            Some(api::class_parameter_value::ValueOneof::IntValue(7))
        );
    }

    #[test]
    fn encode_parameter_set_rejects_unknown_keys() {
        let parameter_info = api::ClassParameterInfo {
            format:
                api::class_parameter_info::ParameterSerializationFormat::ParamSerializationFormatProto
                    as i32,
            schema: vec![api::ClassParameterSpec {
                name: "alpha".to_string(),
                r#type: ParameterType::ParamTypeString as i32,
                has_default: false,
                default_oneof: None,
                full_type: None,
            }],
        };

        let mut parameters = BTreeMap::new();
        parameters.insert("beta".to_string(), ClsParameterValue::from("hello"));

        let error = encode_parameter_set(Some(&parameter_info), &parameters).unwrap_err();
        assert_eq!(
            error.to_string(),
            "invalid input: unknown class parameter(s): beta"
        );
    }

    #[test]
    fn validate_parameter_format_rejects_legacy_schema() {
        let metadata = FunctionHandleMetadata {
            function_name: "Model.*".to_string(),
            class_parameter_info: Some(api::ClassParameterInfo {
                format: api::class_parameter_info::ParameterSerializationFormat::ParamSerializationFormatPickle
                    as i32,
                schema: vec![api::ClassParameterSpec {
                    name: "alpha".to_string(),
                    r#type: ParameterType::ParamTypeString as i32,
                    has_default: false,
                    default_oneof: None,
                    full_type: None,
                }],
            }),
            ..Default::default()
        };

        let error = validate_class_parameter_format(Some(&metadata)).unwrap_err();
        assert_eq!(
            error.to_string(),
            "invalid input: class 'Model.*' parameter format is unsupported by modal-rs: PARAM_SERIALIZATION_FORMAT_PICKLE"
        );
    }

    #[test]
    fn class_instance_binds_methods_to_the_service_function_id() {
        let mut method_metadata = HashMap::new();
        method_metadata.insert(
            "run".to_string(),
            FunctionHandleMetadata {
                use_method_name: "run".to_string(),
                ..Default::default()
            },
        );

        let instance = class_instance_from_metadata(
            "fu-bound".to_string(),
            "demo-app",
            "Model",
            "main",
            &method_metadata,
        );

        let method = instance.method("run").unwrap();
        assert_eq!(instance.function_id(), "fu-bound");
        assert_eq!(method.id(), "fu-bound");
        assert_eq!(method.app_name(), "demo-app");
        assert_eq!(method.name(), "Model.run");
        assert_eq!(
            method
                .handle_metadata()
                .and_then(|metadata| (!metadata.use_method_name.is_empty())
                    .then_some(metadata.use_method_name.as_str())),
            Some("run")
        );
    }
}
