use std::collections::HashMap;
use std::env;
use std::error::Error as StdError;
use std::io;
use std::process::Command;
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};

use modal_rs::app::AppListOptions;
use modal_rs::{
    AppOptions, AppStopSource, FunctionCreateSpec, FunctionDefinition, FunctionFromNameOptions,
    FunctionKind, FunctionPrecreateSpec, ModalClient, PreparedFunctionDeploymentSpec,
};
use serde_json::Value;

const APP_ENV: &str = "MODALRS_FUNCTION_TEST_APP";
const FUNCTION_ENV: &str = "MODALRS_FUNCTION_TEST_FUNCTION";
const ENVIRONMENT_ENV: &str = "MODALRS_FUNCTION_TEST_ENV";
const UNARY_INPUT_ENV: &str = "MODALRS_FUNCTION_TEST_UNARY_INPUT";
const UNARY_EXPECTED_ENV: &str = "MODALRS_FUNCTION_TEST_UNARY_EXPECTED";
const MAP_INPUTS_ENV: &str = "MODALRS_FUNCTION_TEST_MAP_INPUTS";
const MAP_EXPECTED_ENV: &str = "MODALRS_FUNCTION_TEST_MAP_EXPECTED";
const RUN_AUTHORING_CREATE_ENV: &str = "MODALRS_FUNCTION_TEST_RUN_AUTHORING_CREATE";
const PREPARED_IMAGE_ID_ENV: &str = "MODALRS_PREPARED_FUNCTION_TEST_IMAGE_ID";
const PREPARED_ENVIRONMENT_ENV: &str = "MODALRS_PREPARED_FUNCTION_TEST_ENV";
const PREPARED_PYTHON_ENV: &str = "MODALRS_PREPARED_FUNCTION_TEST_PYTHON";

#[derive(Debug, Clone)]
struct LiveFixture {
    app_name: String,
    function_name: String,
    environment: String,
    unary_input: i64,
    unary_expected: i64,
    map_inputs: Vec<i64>,
    map_expected: Vec<i64>,
}

#[tokio::test]
#[ignore = "requires live Modal credentials and MODALRS_FUNCTION_TEST_* env vars"]
async fn function_unary_live_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = load_fixture()?;
    let mut client = ModalClient::connect().await?;

    let function = client
        .functions()
        .from_name(
            &fixture.app_name,
            &fixture.function_name,
            FunctionFromNameOptions::default().with_environment_name(fixture.environment.clone()),
        )
        .await?;

    if env::var(RUN_AUTHORING_CREATE_ENV).as_deref() == Ok("1") {
        let app_id = lookup_app_id(&mut client, &fixture.app_name, &fixture.environment).await?;
        let existing_function_id = function.id().to_string();

        let precreate = client
            .functions()
            .precreate(
                FunctionPrecreateSpec::new(
                    app_id.clone(),
                    fixture.function_name.clone(),
                    FunctionKind::Function,
                )
                .with_existing_function_id(existing_function_id.clone()),
            )
            .await?;
        assert!(!precreate.function_id.is_empty());

        let create = client
            .functions()
            .create(
                FunctionCreateSpec::new(
                    app_id,
                    FunctionDefinition::new("modalrs.integration", fixture.function_name.clone()),
                )
                .with_existing_function_id(existing_function_id),
            )
            .await?;
        assert!(!create.function_id.is_empty());
    }

    let output: i64 = function.remote(&mut client, (fixture.unary_input,)).await?;
    assert_eq!(output, fixture.unary_expected);
    Ok(())
}

#[tokio::test]
#[ignore = "requires live Modal credentials and MODALRS_FUNCTION_TEST_* env vars"]
async fn function_map_live_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = load_fixture()?;
    let mut client = ModalClient::connect().await?;

    let function = client
        .functions()
        .from_name(
            &fixture.app_name,
            &fixture.function_name,
            FunctionFromNameOptions::default().with_environment_name(fixture.environment.clone()),
        )
        .await?;

    let outputs: Vec<i64> = function
        .map(&mut client, fixture.map_inputs.clone())
        .await?;
    assert_eq!(outputs, fixture.map_expected);
    Ok(())
}

#[tokio::test]
#[ignore = "requires live Modal credentials and MODALRS_FUNCTION_TEST_* env vars"]
async fn function_map_cancel_live_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = load_fixture()?;
    let mut client = ModalClient::connect().await?;

    let function = client
        .functions()
        .from_name(
            &fixture.app_name,
            &fixture.function_name,
            FunctionFromNameOptions::default().with_environment_name(fixture.environment.clone()),
        )
        .await?;

    let mut inputs = fixture.map_inputs.clone();
    if inputs.len() < 64 {
        inputs.extend(0..64);
    }

    let call = function.spawn_map(&mut client, inputs).await?;
    call.cancel(&mut client, true).await?;
    tokio::time::sleep(Duration::from_millis(500)).await;
    Ok(())
}

#[tokio::test]
#[ignore = "requires live Modal credentials, local cloudpickle, and agpy image discovery"]
async fn deploy_prepared_function_live_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    let mut client = ModalClient::connect().await?;
    let environment = prepared_test_environment(&client)?;
    let image_id = discover_image_id(PREPARED_IMAGE_ID_ENV)?;
    let function_serialized = prepare_function_payload()?;
    let app_name = unique_name("modalrs-prepared-fn-live");
    let function_tag = "double".to_string();
    let spec = PreparedFunctionDeploymentSpec::new(
        app_name.clone(),
        function_tag.clone(),
        FunctionDefinition::new("modalrs.prepared_fixture", "double")
            .with_image_id(image_id.clone())
            .with_function_serialized(function_serialized.clone()),
    )
    .with_environment_name(environment.clone());

    let mut created_app = false;
    let test_result = async {
        let deploy = match client.functions().deploy_prepared(spec.clone()).await {
            Ok(deploy) => deploy,
            Err(helper_err) => {
                let diagnostic = diagnose_prepared_deployment_failure(
                    &mut client,
                    &app_name,
                    &function_tag,
                    &environment,
                    &image_id,
                    &function_serialized,
                )
                .await;
                return Err(boxed_error(format!(
                    "deploy_prepared failed: {helper_err}; low-level diagnostic: {diagnostic}"
                )));
            }
        };
        created_app = true;

        let lookup = client
            .functions()
            .from_name(
                &app_name,
                &function_tag,
                FunctionFromNameOptions::default().with_environment_name(environment.clone()),
            )
            .await?;

        assert_eq!(lookup.id(), deploy.function.id());
        let output: i64 = lookup.remote(&mut client, (21i64,)).await?;
        assert_eq!(output, 42);

        Ok::<(), Box<dyn StdError>>(())
    }
    .await;

    if created_app {
        let cleanup_result = cleanup_app(&mut client, &app_name, &environment).await;
        if test_result.is_ok() {
            cleanup_result?;
        }
    }

    test_result
}

fn load_fixture() -> Result<LiveFixture, Box<dyn std::error::Error>> {
    let app_name = required_env(APP_ENV)?;
    let function_name = required_env(FUNCTION_ENV)?;
    let environment = env::var(ENVIRONMENT_ENV).unwrap_or_else(|_| "main".to_string());
    let unary_input = parse_i64_env(UNARY_INPUT_ENV, 1)?;
    let unary_expected = parse_i64_env(UNARY_EXPECTED_ENV, unary_input)?;
    let map_inputs = parse_csv_i64_env(MAP_INPUTS_ENV, &[1, 2, 3])?;
    let map_expected = parse_csv_i64_env(MAP_EXPECTED_ENV, &map_inputs)?;

    if map_inputs.is_empty() {
        return Err("MODALRS_FUNCTION_TEST_MAP_INPUTS cannot be empty".into());
    }
    if map_inputs.len() != map_expected.len() {
        return Err(format!(
            "{} and {} must have the same number of values",
            MAP_INPUTS_ENV, MAP_EXPECTED_ENV
        )
        .into());
    }

    Ok(LiveFixture {
        app_name,
        function_name,
        environment,
        unary_input,
        unary_expected,
        map_inputs,
        map_expected,
    })
}

fn required_env(name: &str) -> Result<String, Box<dyn std::error::Error>> {
    let value = env::var(name)
        .map_err(|_| format!("{name} must be set for live function integration tests"))?;
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(format!("{name} cannot be empty").into());
    }
    Ok(trimmed.to_string())
}

fn parse_i64_env(name: &str, default: i64) -> Result<i64, Box<dyn std::error::Error>> {
    match env::var(name) {
        Ok(value) => value
            .trim()
            .parse::<i64>()
            .map_err(|err| format!("failed to parse {name} as i64: {err}").into()),
        Err(env::VarError::NotPresent) => Ok(default),
        Err(err) => Err(format!("failed to read {name}: {err}").into()),
    }
}

fn parse_csv_i64_env(name: &str, default: &[i64]) -> Result<Vec<i64>, Box<dyn std::error::Error>> {
    match env::var(name) {
        Ok(value) => value
            .split(',')
            .map(|part| {
                let trimmed = part.trim();
                if trimmed.is_empty() {
                    return Err(format!("{name} contains an empty item"));
                }
                trimmed
                    .parse::<i64>()
                    .map_err(|err| format!("failed to parse '{trimmed}' in {name} as i64: {err}"))
            })
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|err| err.into()),
        Err(env::VarError::NotPresent) => Ok(default.to_vec()),
        Err(err) => Err(format!("failed to read {name}: {err}").into()),
    }
}

async fn lookup_app_id(
    client: &mut ModalClient,
    app_name: &str,
    environment: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let apps = client
        .apps()
        .list(environment, AppListOptions::default())
        .await?;
    apps.into_iter()
        .find(|app| app.name == app_name)
        .map(|app| app.id)
        .ok_or_else(|| {
            format!("could not find app '{app_name}' in environment '{environment}' for live tests")
                .into()
        })
}

fn prepared_test_environment(client: &ModalClient) -> Result<String, Box<dyn std::error::Error>> {
    match env::var(PREPARED_ENVIRONMENT_ENV) {
        Ok(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                return Err(boxed_error(format!(
                    "{PREPARED_ENVIRONMENT_ENV} cannot be empty when set"
                )));
            }
            Ok(trimmed.to_string())
        }
        Err(env::VarError::NotPresent) => Ok(client.environment().unwrap_or("main").to_string()),
        Err(err) => Err(boxed_error(format!(
            "failed to read {PREPARED_ENVIRONMENT_ENV}: {err}"
        ))),
    }
}

fn discover_image_id(env_name: &str) -> Result<String, Box<dyn std::error::Error>> {
    if let Ok(image_id) = env::var(env_name) {
        let trimmed = image_id.trim();
        if trimmed.is_empty() {
            return Err(boxed_error(format!("{env_name} cannot be empty when set")));
        }
        return Ok(trimmed.to_string());
    }

    let output = Command::new("agpy")
        .args(["i", "id", "--codex"])
        .output()
        .map_err(|err| boxed_error(format!("failed to run `agpy i id --codex`: {err}")))?;
    if !output.status.success() {
        return Err(boxed_error(format!(
            "`agpy i id --codex` failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }

    let payload: Value = serde_json::from_slice(&output.stdout)
        .map_err(|err| boxed_error(format!("failed to parse JSON from agpy output: {err}")))?;
    let image_id = payload
        .get("image_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| boxed_error("agpy output did not include a non-empty image_id"))?;
    Ok(image_id.to_string())
}

fn prepare_function_payload() -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let python = prepared_python_binary();
    let output = Command::new(&python)
        .args([
            "-c",
            "import sys\nfrom modal._serialization import serialize\n\ndef double(x):\n    return x * 2\n\nsys.stdout.buffer.write(serialize(double))\n",
        ])
        .output()
        .map_err(|err| {
            boxed_error(format!(
                "failed to run {python} for serialized payload generation: {err}"
            ))
        })?;
    if !output.status.success() {
        return Err(boxed_error(format!(
            "{python} serialized payload generation failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    if output.stdout.is_empty() {
        return Err(boxed_error(
            "serialized payload generation returned empty bytes",
        ));
    }
    Ok(output.stdout)
}

fn prepared_python_binary() -> String {
    match env::var(PREPARED_PYTHON_ENV) {
        Ok(value) if !value.trim().is_empty() => value.trim().to_string(),
        _ => {
            if Command::new("python3.12")
                .arg("--version")
                .output()
                .is_ok_and(|output| output.status.success())
            {
                "python3.12".to_string()
            } else {
                "python3".to_string()
            }
        }
    }
}

async fn diagnose_prepared_deployment_failure(
    client: &mut ModalClient,
    app_name: &str,
    function_tag: &str,
    environment: &str,
    image_id: &str,
    function_serialized: &[u8],
) -> String {
    let app = match client
        .get_or_create_app(app_name, environment, AppOptions::create_if_missing())
        .await
    {
        Ok(app) => app,
        Err(err) => return format!("app lookup/create failed: {err}"),
    };

    let precreate = match client
        .functions()
        .precreate(FunctionPrecreateSpec::new(
            app.id.clone(),
            function_tag.to_string(),
            FunctionKind::Function,
        ))
        .await
    {
        Ok(result) => result,
        Err(err) => return format!("function precreate failed: {err}"),
    };

    let create = match client
        .functions()
        .create(
            FunctionCreateSpec::new(
                app.id.clone(),
                FunctionDefinition::new("modalrs.prepared_fixture", "double")
                    .with_image_id(image_id.to_string())
                    .with_function_serialized(function_serialized.to_vec()),
            )
            .with_app_name(app_name.to_string()),
        )
        .await
    {
        Ok(result) => result,
        Err(err) => return format!("function create failed: {err}"),
    };

    let Some(definition_id) = create
        .handle_info
        .as_ref()
        .and_then(|info| info.definition_id.clone())
        .or_else(|| {
            precreate
                .handle_info
                .as_ref()
                .and_then(|info| info.definition_id.clone())
        })
    else {
        return "publish preparation failed: missing definition_id in handle metadata".to_string();
    };

    let mut function_ids = HashMap::new();
    function_ids.insert(function_tag.to_string(), create.function_id.clone());
    let mut definition_ids = HashMap::new();
    definition_ids.insert(create.function_id.clone(), definition_id);

    if let Err(err) = client
        .apps()
        .publish(
            &app,
            modal_rs::AppPublishOptions::default()
                .with_name(app_name.to_string())
                .with_function_ids(function_ids)
                .with_definition_ids(definition_ids),
        )
        .await
    {
        return format!("app publish failed: {err}");
    }

    let function = match client
        .functions()
        .from_name(
            app_name,
            function_tag,
            FunctionFromNameOptions::default().with_environment_name(environment.to_string()),
        )
        .await
    {
        Ok(function) => function,
        Err(err) => return format!("function lookup failed: {err}"),
    };

    match function.remote::<_, i64>(client, (21i64,)).await {
        Ok(value) => format!("manual low-level deployment succeeded with result {value}"),
        Err(err) => format!("function invoke failed: {err}"),
    }
}

async fn cleanup_app(
    client: &mut ModalClient,
    app_name: &str,
    environment: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    match client
        .apps()
        .from_name(app_name, environment, AppOptions::default())
        .await
    {
        Ok(app) => {
            if let Err(err) = client.apps().stop(&app, AppStopSource::Cli).await {
                if !is_not_found(&err) {
                    return Err(Box::new(err));
                }
            }
        }
        Err(err) => {
            if !is_not_found(&err) {
                return Err(Box::new(err));
            }
        }
    }

    Ok(())
}

fn is_not_found(err: &modal_rs::Error) -> bool {
    matches!(err, modal_rs::Error::Status(status) if status.code() == tonic::Code::NotFound)
}

fn unique_name(prefix: &str) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{prefix}-{now}-{}", std::process::id())
}

fn boxed_error(message: impl Into<String>) -> Box<dyn std::error::Error> {
    Box::new(io::Error::other(message.into()))
}
