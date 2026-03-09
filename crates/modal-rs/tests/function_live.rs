use std::env;
use std::time::Duration;

use modal_rs::app::AppListOptions;
use modal_rs::{
    FunctionCreateSpec, FunctionDefinition, FunctionFromNameOptions, FunctionKind,
    FunctionPrecreateSpec, ModalClient,
};

const APP_ENV: &str = "MODALRS_FUNCTION_TEST_APP";
const FUNCTION_ENV: &str = "MODALRS_FUNCTION_TEST_FUNCTION";
const ENVIRONMENT_ENV: &str = "MODALRS_FUNCTION_TEST_ENV";
const UNARY_INPUT_ENV: &str = "MODALRS_FUNCTION_TEST_UNARY_INPUT";
const UNARY_EXPECTED_ENV: &str = "MODALRS_FUNCTION_TEST_UNARY_EXPECTED";
const MAP_INPUTS_ENV: &str = "MODALRS_FUNCTION_TEST_MAP_INPUTS";
const MAP_EXPECTED_ENV: &str = "MODALRS_FUNCTION_TEST_MAP_EXPECTED";
const RUN_AUTHORING_CREATE_ENV: &str = "MODALRS_FUNCTION_TEST_RUN_AUTHORING_CREATE";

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
