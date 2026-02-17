use std::time;

use agent::{
    codex::{self, CodexCommand, CodexModel},
    image::get_or_build_image,
    sandbox::{create_or_get_sandbox, get_sandbox_options},
    volumes::{get_codex_config_volume, get_workdir_volume},
};
use modal_rs::{AppOptions, ModalClient, SecretFromNameOptions, VolumeDeleteOptions};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _guard = modal_rs::enable_output();
    let mut client = ModalClient::connect().await?;
    let app = client
        .apps()
        .from_name("agent", "main", AppOptions::create_if_missing())
        .await?;
    let image = get_or_build_image(
        &mut client,
        &app,
        std::env::var("MODAL_IMAGE_ID").ok().as_deref(),
    )
    .await?;
    println!("Using image ID: {}", image.id().unwrap());

    let secrets = vec![
        client
            .secrets()
            .from_name(
                "github",
                &app.environment,
                SecretFromNameOptions::default()
                    .with_required_keys(vec!["GITHUB_TOKEN".to_string()]),
            )
            .await?,
    ];

    // Get or Create volumes
    let workdir_volume = get_workdir_volume(&mut client, &app).await?;
    let codex_config_volume = get_codex_config_volume(&mut client, &app, true).await?;

    let start_time = time::SystemTime::now();
    let sandbox = create_or_get_sandbox(
        &mut client,
        None,
        &app,
        &image,
        get_sandbox_options(Some(secrets), &codex_config_volume, Some(&workdir_volume)),
    )
    .await?;

    let end_time = time::SystemTime::now();
    println!(
        "Sandbox created in {:?}. ID: {}",
        end_time.duration_since(start_time).unwrap(),
        sandbox.id()
    );

    println!("Executing codex...");
    let start_time = time::SystemTime::now();
    let command = CodexCommand::new("Say hi in 20 languages, 2 of which are ancient.".to_string())
        .with_model(CodexModel::Gpt53CodexSpark)
        .with_output_json(false);
    let exit_status = codex::stream_to_stdio(&mut client, &sandbox, &command).await?;

    let end_time = time::SystemTime::now();
    println!(
        "Codex executed in {:?}",
        end_time.duration_since(start_time).unwrap()
    );

    if !exit_status.is_success() {
        return Err(anyhow::anyhow!(
            "Failed to execute codex: {:?}",
            exit_status
        ));
    }

    sandbox.terminate(&mut client).await?;
    client
        .volumes()
        .delete(
            workdir_volume.name().unwrap(),
            &app.environment,
            VolumeDeleteOptions::default(),
        )
        .await?;

    Ok(())
}
