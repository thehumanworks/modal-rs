use std::path::PathBuf;

use anyhow::{Result, anyhow, bail};
use modal_rs::{AppOptions, Image, ImageFromRegistryOptions, ModalClient};
use serde::Serialize;

pub const DEFAULT_IMAGE_BUILD_APP_NAME: &str = "modalrs-image-build";

#[derive(Debug, Clone)]
pub enum ImageBuildBase {
    DebianSlim,
    RegistryTag(String),
    ImageId(String),
}

#[derive(Debug, Clone)]
pub struct ImageCopySpec {
    pub local_path: PathBuf,
    pub remote_path: String,
}

#[derive(Debug, Clone)]
pub struct ImageBuildRecipe {
    pub app_name: String,
    pub base: ImageBuildBase,
    pub add_python: Option<String>,
    pub apt_packages: Vec<String>,
    pub pip_packages: Vec<String>,
    pub requirements_path: Option<PathBuf>,
    pub copy_files: Vec<ImageCopySpec>,
    pub copy_dirs: Vec<ImageCopySpec>,
    pub run_commands: Vec<String>,
    pub env_vars: Vec<(String, String)>,
    pub workdir: Option<String>,
    pub force_build: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImageBuildResult {
    pub image_id: String,
    pub app_id: String,
    pub app_name: String,
    pub environment: String,
}

pub async fn build_image(
    client: &mut ModalClient,
    environment: &str,
    recipe: ImageBuildRecipe,
) -> Result<ImageBuildResult> {
    let app = client
        .apps()
        .from_name(
            &recipe.app_name,
            environment,
            AppOptions::create_if_missing(),
        )
        .await?;

    let mut deferred_add_python = recipe.add_python.clone();
    let mut image = match &recipe.base {
        ImageBuildBase::DebianSlim => Image::debian_slim(),
        ImageBuildBase::RegistryTag(tag) => {
            if deferred_add_python.is_some() {
                let image = Image::from_registry_with_options(
                    tag.clone(),
                    ImageFromRegistryOptions {
                        registry_auth: None,
                        add_python: deferred_add_python.take(),
                    },
                )?;
                deferred_add_python = None;
                image
            } else {
                Image::from_registry(tag.clone())
            }
        }
        ImageBuildBase::ImageId(id) => Image::from_id(id.clone()),
    };

    if let Some(version) = deferred_add_python {
        image = image.add_python(Some(version))?;
    }
    if !recipe.apt_packages.is_empty() {
        image = image.apt_install(recipe.apt_packages)?;
    }
    if !recipe.pip_packages.is_empty() {
        image = image.pip_install(recipe.pip_packages)?;
    }
    if let Some(requirements_path) = &recipe.requirements_path {
        image = image.pip_install_from_requirements(requirements_path)?;
    }
    for file in &recipe.copy_files {
        image = image.add_local_file(&file.local_path, file.remote_path.clone())?;
    }
    for directory in &recipe.copy_dirs {
        image = image.add_local_dir(&directory.local_path, directory.remote_path.clone())?;
    }
    if !recipe.env_vars.is_empty() {
        image = image.env(recipe.env_vars)?;
    }
    if let Some(workdir) = recipe.workdir {
        image = image.workdir(workdir)?;
    }
    if !recipe.run_commands.is_empty() {
        image = image.run_commands(recipe.run_commands)?;
    }
    if recipe.force_build {
        image = image.with_force_build();
    }

    image.build(client, &app).await?;
    let image_id = image.id()?.to_string();
    Ok(ImageBuildResult {
        image_id,
        app_id: app.id.clone(),
        app_name: app.name.clone(),
        environment: app.environment.clone(),
    })
}

pub fn parse_image_build_base(from: Option<&str>, debian_slim: bool) -> Result<ImageBuildBase> {
    if let Some(from) = from {
        let trimmed = from.trim();
        if trimmed.is_empty() {
            bail!("--from cannot be empty");
        }
        if debian_slim {
            bail!("use either --from or --debian-slim, not both");
        }
        if trimmed.starts_with("im-") {
            return Ok(ImageBuildBase::ImageId(trimmed.to_string()));
        }
        return Ok(ImageBuildBase::RegistryTag(trimmed.to_string()));
    }
    if debian_slim {
        return Ok(ImageBuildBase::DebianSlim);
    }
    Ok(ImageBuildBase::DebianSlim)
}

pub fn parse_image_copy_spec(raw: &str, flag_name: &str) -> Result<ImageCopySpec> {
    let Some((local, remote)) = raw.split_once(':') else {
        bail!("{flag_name} expects LOCAL_PATH:REMOTE_PATH, got '{raw}'");
    };
    let local = local.trim();
    let remote = remote.trim();
    if local.is_empty() || remote.is_empty() {
        bail!("{flag_name} expects LOCAL_PATH:REMOTE_PATH, got '{raw}'");
    }
    Ok(ImageCopySpec {
        local_path: PathBuf::from(local),
        remote_path: remote.to_string(),
    })
}

pub fn parse_env_assignments(assignments: &[String]) -> Result<Vec<(String, String)>> {
    assignments
        .iter()
        .map(|assignment| {
            let Some((key, value)) = assignment.split_once('=') else {
                return Err(anyhow!("expected KEY=VALUE, got '{assignment}'"));
            };
            let key = key.trim();
            if key.is_empty() {
                return Err(anyhow!("env var keys cannot be empty"));
            }
            Ok((key.to_string(), value.to_string()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        ImageBuildBase, parse_env_assignments, parse_image_build_base, parse_image_copy_spec,
    };

    #[test]
    fn parse_image_build_base_defaults_to_debian_slim() {
        let base = parse_image_build_base(None, false).unwrap();
        assert!(matches!(base, ImageBuildBase::DebianSlim));
    }

    #[test]
    fn parse_image_build_base_from_image_id() {
        let base = parse_image_build_base(Some("im-123"), false).unwrap();
        let ImageBuildBase::ImageId(image_id) = base else {
            panic!("expected image id base");
        };
        assert_eq!(image_id, "im-123");
    }

    #[test]
    fn parse_image_copy_spec_requires_colon() {
        let err = parse_image_copy_spec("only-local", "--copy-file").unwrap_err();
        assert!(
            err.to_string()
                .contains("--copy-file expects LOCAL_PATH:REMOTE_PATH")
        );
    }

    #[test]
    fn parse_image_copy_spec_parses_local_and_remote_paths() {
        let spec = parse_image_copy_spec("./local.txt:/app/local.txt", "--copy-file").unwrap();
        assert_eq!(spec.local_path.to_string_lossy(), "./local.txt");
        assert_eq!(spec.remote_path, "/app/local.txt");
    }

    #[test]
    fn parse_env_assignments_parses_key_value_pairs() {
        let parsed =
            parse_env_assignments(&["A=1".to_string(), "HELLO=world".to_string()]).unwrap();
        assert_eq!(
            parsed,
            vec![
                ("A".to_string(), "1".to_string()),
                ("HELLO".to_string(), "world".to_string()),
            ]
        );
    }
}
