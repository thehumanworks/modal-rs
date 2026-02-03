use std::path::PathBuf;

use std::str::FromStr;

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use modal_rs::agent_images::{
    AgentImageKind, BaseImageOptions, DEFAULT_IMAGE_BUILDER_APP, build_base_image,
    build_claude_code_image, build_codex_image, build_gemini_image, build_opencode_image,
    ensure_image_builder_app, get_base_image, get_claude_code_image, get_codex_image,
    get_gemini_image, get_opencode_image, set_agent_image_id,
};
use modal_rs::{AppOptions, ImageDockerfileCommandsOptions, ModalClient};

use crate::commands::env_name;

#[derive(Args)]
pub struct ImageArgs {
    #[command(subcommand)]
    pub command: ImageCommands,
}

#[derive(Subcommand)]
pub enum ImageCommands {
    /// Build an image
    Build {
        #[arg(long, help = "Dockerfile path")]
        dockerfile: Option<String>,
        #[arg(long, help = "Build context directory", default_value = ".")]
        context: String,
        #[arg(long = "from", help = "Base image tag")]
        from: Option<String>,
        #[arg(long, help = "App name", default_value = "modalrs")]
        app: String,
        #[arg(long, help = "Dockerfile command")]
        command: Vec<String>,
    },
    /// Build or manage agent images
    Agent {
        #[command(subcommand)]
        command: AgentCommands,
    },
}

#[derive(Subcommand)]
pub enum AgentCommands {
    /// Build an agent image and store its ID
    Build {
        #[arg(help = "Agent image name (base, codex, claude_code, gemini, opencode)")]
        name: String,
        #[arg(long, help = "App name", default_value = DEFAULT_IMAGE_BUILDER_APP)]
        app: String,
    },
    /// Get an agent image ID (builds if missing)
    Get {
        #[arg(help = "Agent image name (base, codex, claude_code, gemini, opencode)")]
        name: String,
        #[arg(long, help = "App name", default_value = DEFAULT_IMAGE_BUILDER_APP)]
        app: String,
    },
    /// Set the stored image ID for an agent image
    Set {
        #[arg(help = "Agent image name (base, codex, claude_code, gemini, opencode)")]
        name: String,
        #[arg(help = "Image ID to store")]
        image_id: String,
    },
}

pub async fn run(args: ImageArgs, env: Option<String>) -> Result<()> {
    match args.command {
        ImageCommands::Build {
            dockerfile,
            context,
            from,
            app,
            command,
        } => build(env, dockerfile, context, from, app, command).await,
        ImageCommands::Agent { command } => agent(env, command).await,
    }
}

async fn build(
    env: Option<String>,
    dockerfile: Option<String>,
    context: String,
    from: Option<String>,
    app_name: String,
    command: Vec<String>,
) -> Result<()> {
    let context_path = PathBuf::from(&context);
    let dockerfile_path = dockerfile
        .map(PathBuf::from)
        .unwrap_or_else(|| context_path.join("Dockerfile"));

    let dockerfile_exists = dockerfile_path.exists();

    let (base_tag, mut commands) = if dockerfile_exists {
        let contents = std::fs::read_to_string(&dockerfile_path).with_context(|| {
            format!("Failed to read Dockerfile at {}", dockerfile_path.display())
        })?;
        let (base_tag, commands) = parse_dockerfile(&contents)?;
        (base_tag, commands)
    } else {
        let base_tag = from.ok_or_else(|| {
            anyhow::anyhow!("No Dockerfile found and no --from base image provided.")
        })?;
        if command.is_empty() {
            bail!("No Dockerfile found and no --command provided.");
        }
        (base_tag, Vec::new())
    };

    if !command.is_empty() {
        commands.extend(command);
    }

    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;

    let app = client
        .app()
        .from_name(&app_name, &environment, AppOptions::create_if_missing())
        .await?;

    let mut image = client
        .image()
        .from_registry(base_tag)
        .dockerfile_commands(commands, ImageDockerfileCommandsOptions::default())?;

    image.build(&mut client, &app).await?;
    println!("{}", image.id()?);
    Ok(())
}

fn parse_dockerfile(contents: &str) -> Result<(String, Vec<String>)> {
    let mut base_tag: Option<String> = None;
    let mut commands = Vec::new();

    for (line_no, line) in contents.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        let mut parts = trimmed.split_whitespace();
        let directive = parts.next().unwrap_or("");
        if directive.eq_ignore_ascii_case("FROM") {
            if base_tag.is_some() {
                bail!("Multiple FROM instructions found; multi-stage builds are not supported.");
            }
            let tag = parts.next().ok_or_else(|| {
                anyhow::anyhow!("FROM requires a base image tag on line {}", line_no + 1)
            })?;
            if parts.next().is_some() {
                bail!(
                    "Unsupported FROM syntax on line {}. Use 'FROM <tag>'.",
                    line_no + 1
                );
            }
            base_tag = Some(tag.to_string());
            continue;
        }

        if base_tag.is_none() {
            bail!(
                "Dockerfile command before first FROM is not supported (line {}).",
                line_no + 1
            );
        }

        commands.push(trimmed.to_string());
    }

    let base_tag =
        base_tag.ok_or_else(|| anyhow::anyhow!("Dockerfile is missing a FROM instruction."))?;
    Ok((base_tag, commands))
}

async fn agent(env: Option<String>, command: AgentCommands) -> Result<()> {
    match command {
        AgentCommands::Build { name, app } => agent_build(env, name, app).await,
        AgentCommands::Get { name, app } => agent_get(env, name, app).await,
        AgentCommands::Set { name, image_id } => agent_set(env, name, image_id).await,
    }
}

async fn agent_build(env: Option<String>, name: String, app_name: String) -> Result<()> {
    let kind = AgentImageKind::from_str(&name)?;
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;
    let app = ensure_image_builder_app(&mut client, &environment, &app_name).await?;

    let image = match kind {
        AgentImageKind::Base => {
            build_base_image(&mut client, &environment, &app, BaseImageOptions::default()).await?
        }
        AgentImageKind::Codex => build_codex_image(&mut client, &environment, &app).await?,
        AgentImageKind::ClaudeCode => {
            build_claude_code_image(&mut client, &environment, &app).await?
        }
        AgentImageKind::Gemini => build_gemini_image(&mut client, &environment, &app).await?,
        AgentImageKind::Opencode => build_opencode_image(&mut client, &environment, &app).await?,
    };

    println!("{}", image.id()?);
    Ok(())
}

async fn agent_get(env: Option<String>, name: String, app_name: String) -> Result<()> {
    let kind = AgentImageKind::from_str(&name)?;
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;
    let app = ensure_image_builder_app(&mut client, &environment, &app_name).await?;

    let image = match kind {
        AgentImageKind::Base => get_base_image(&mut client, &environment, &app, true).await?,
        AgentImageKind::Codex => get_codex_image(&mut client, &environment, &app, true).await?,
        AgentImageKind::ClaudeCode => {
            get_claude_code_image(&mut client, &environment, &app, true).await?
        }
        AgentImageKind::Gemini => get_gemini_image(&mut client, &environment, &app, true).await?,
        AgentImageKind::Opencode => {
            get_opencode_image(&mut client, &environment, &app, true).await?
        }
    };

    println!("{}", image.id()?);
    Ok(())
}

async fn agent_set(env: Option<String>, name: String, image_id: String) -> Result<()> {
    let kind = AgentImageKind::from_str(&name)?;
    let mut client = ModalClient::connect().await?;
    let environment = env_name(&mut client, env).await?;
    set_agent_image_id(&mut client, &environment, kind, &image_id).await?;
    println!("{}", image_id);
    Ok(())
}
