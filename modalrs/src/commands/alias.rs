use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use serde::{Deserialize, Serialize};

use crate::cli::Cli;
use crate::commands::output::OutputStyle;

#[derive(Args)]
pub struct AliasArgs {
    #[command(subcommand)]
    pub command: AliasCommands,
}

#[derive(Subcommand)]
pub enum AliasCommands {
    /// List saved aliases
    List,
    /// Show an alias
    Show {
        #[arg(help = "Alias name")]
        name: String,
    },
    /// Save or update an alias
    Set {
        #[arg(help = "Alias name")]
        name: String,
        #[arg(
            help = "Command to run (use -- to pass flags)",
            trailing_var_arg = true,
            allow_hyphen_values = true,
            num_args = 1..
        )]
        command: Vec<String>,
    },
    /// Remove an alias
    Remove {
        #[arg(help = "Alias name")]
        name: String,
    },
    /// Run an alias
    Run {
        #[arg(help = "Alias name")]
        name: String,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct AliasConfig {
    #[serde(default)]
    aliases: BTreeMap<String, Vec<String>>, // name -> argv
}

pub async fn run(args: AliasArgs, env: Option<String>) -> Result<()> {
    match args.command {
        AliasCommands::List => list_aliases(),
        AliasCommands::Show { name } => show_alias(&name),
        AliasCommands::Set { name, command } => set_alias(&name, command),
        AliasCommands::Remove { name } => remove_alias(&name),
        AliasCommands::Run { name, args } => run_alias(&name, args, env).await,
    }
}

fn list_aliases() -> Result<()> {
    let config = load_aliases()?;
    let style = OutputStyle::stdout();

    if config.aliases.is_empty() {
        println!("{}", style.subtle("No aliases defined."));
        return Ok(());
    }

    if style.is_tty() {
        println!(
            "{}",
            style.header_with_count("Aliases", config.aliases.len())
        );
        println!("{}", style.separator());
        for (name, command) in &config.aliases {
            let rendered = format_command(command);
            println!(
                "{} {}",
                style.bullet(style.accent(name)),
                style.subtle(&rendered)
            );
        }
    } else {
        for (name, command) in &config.aliases {
            let rendered = format_command(command);
            println!("{} = {}", name, rendered);
        }
    }

    Ok(())
}

fn show_alias(name: &str) -> Result<()> {
    validate_alias_name(name)?;
    let config = load_aliases()?;
    let Some(command) = config.aliases.get(name) else {
        bail!("Alias '{}' not found", name);
    };

    let style = OutputStyle::stdout();
    let rendered = format_command(command);
    if style.is_tty() {
        println!("{}", style.header(&format!("Alias: {name}")));
        println!("{}", style.separator());
        println!("{}", style.kv("Command", rendered));
    } else {
        println!("{}", rendered);
    }

    Ok(())
}

fn set_alias(name: &str, command: Vec<String>) -> Result<()> {
    validate_alias_name(name)?;

    let mut config = load_aliases()?;
    config.aliases.insert(name.to_string(), command);
    store_aliases(&config)?;

    let style = OutputStyle::stdout();
    let message = format!("Saved alias '{name}'");
    if style.is_tty() {
        println!("{}", style.success(&message));
    } else {
        println!("{}", message);
    }

    Ok(())
}

fn remove_alias(name: &str) -> Result<()> {
    validate_alias_name(name)?;

    let mut config = load_aliases()?;
    if config.aliases.remove(name).is_none() {
        bail!("Alias '{}' not found", name);
    }

    store_aliases(&config)?;

    let style = OutputStyle::stdout();
    let message = format!("Removed alias '{name}'");
    if style.is_tty() {
        println!("{}", style.success(&message));
    } else {
        println!("{}", message);
    }

    Ok(())
}

async fn run_alias(name: &str, extra_args: Vec<String>, env: Option<String>) -> Result<()> {
    validate_alias_name(name)?;

    let config = load_aliases()?;
    let Some(command) = config.aliases.get(name) else {
        bail!("Alias '{}' not found", name);
    };

    let argv = build_alias_invocation(command, &extra_args, env.as_deref())?;
    let cli = Cli::parse_from(argv);
    Box::pin(crate::dispatch(cli)).await
}

fn alias_config_path() -> Result<PathBuf> {
    if let Ok(path) = std::env::var("MODALRS_ALIAS_PATH") {
        if path.trim().is_empty() {
            bail!("MODALRS_ALIAS_PATH is set but empty");
        }
        return Ok(PathBuf::from(path));
    }

    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
        && !xdg.trim().is_empty()
    {
        return Ok(PathBuf::from(xdg).join("modalrs").join("aliases.toml"));
    }

    if let Some(home) = std::env::var_os("HOME") {
        return Ok(PathBuf::from(home)
            .join(".config")
            .join("modalrs")
            .join("aliases.toml"));
    }

    bail!("Unable to determine alias config path. Set MODALRS_ALIAS_PATH.")
}

fn load_aliases() -> Result<AliasConfig> {
    let path = alias_config_path()?;
    if !path.exists() {
        return Ok(AliasConfig::default());
    }
    let contents = std::fs::read_to_string(&path)
        .with_context(|| format!("Failed to read aliases file at {}", path.display()))?;
    let config: AliasConfig = toml::from_str(&contents)
        .with_context(|| format!("Failed to parse aliases file at {}", path.display()))?;
    Ok(config)
}

fn store_aliases(config: &AliasConfig) -> Result<()> {
    let path = alias_config_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create directory {}", parent.display()))?;
    }
    let payload = toml::to_string_pretty(config).context("Failed to serialize aliases file")?;
    std::fs::write(&path, payload)
        .with_context(|| format!("Failed to write aliases file at {}", path.display()))?;
    Ok(())
}

fn validate_alias_name(name: &str) -> Result<()> {
    if name.trim().is_empty() {
        bail!("Alias name cannot be empty");
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        bail!("Alias name must be alphanumeric and may include '-' or '_'");
    }
    Ok(())
}

fn format_command(command: &[String]) -> String {
    command
        .iter()
        .map(|token| {
            if token.contains(' ')
                || token.contains('\'')
                || token.contains('\"')
                || token.contains('\\')
            {
                let escaped = token.replace('\"', "\\\"");
                format!("\"{escaped}\"")
            } else {
                token.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn build_alias_invocation(
    command: &[String],
    extra_args: &[String],
    env: Option<&str>,
) -> Result<Vec<String>> {
    if command.is_empty() {
        bail!("Alias command is empty");
    }

    let mut command = command;
    if matches!(
        command.first().map(String::as_str),
        Some("modalrs") | Some("modal")
    ) {
        command = &command[1..];
    }
    if command.is_empty() {
        bail!("Alias command is empty");
    }
    if matches!(command.first().map(String::as_str), Some("alias")) {
        bail!("Alias expands to the alias command, which is not allowed");
    }

    let mut argv = Vec::with_capacity(command.len() + extra_args.len() + 3);
    argv.push("modalrs".to_string());

    let has_env_flag = command
        .iter()
        .chain(extra_args.iter())
        .any(|arg| arg == "--env" || arg == "-e");

    if let Some(env) = env
        && !has_env_flag
    {
        argv.push("--env".to_string());
        argv.push(env.to_string());
    }

    argv.extend(command.iter().cloned());
    argv.extend(extra_args.iter().cloned());
    Ok(argv)
}

#[cfg(test)]
mod tests {
    use super::{
        AliasConfig, alias_config_path, build_alias_invocation, load_aliases, store_aliases,
        validate_alias_name,
    };
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct EnvGuard {
        key: &'static str,
        original: Option<String>,
    }

    impl EnvGuard {
        fn set(key: &'static str, value: &str) -> Self {
            let original = std::env::var(key).ok();
            unsafe {
                std::env::set_var(key, value);
            }
            Self { key, original }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            if let Some(value) = &self.original {
                unsafe {
                    std::env::set_var(self.key, value);
                }
            } else {
                unsafe {
                    std::env::remove_var(self.key);
                }
            }
        }
    }

    fn temp_dir(prefix: &str) -> PathBuf {
        let mut dir = std::env::temp_dir();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        dir.push(format!("modalrs-{prefix}-{nanos}"));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn validates_alias_names() {
        assert!(validate_alias_name("ok_name-1").is_ok());
        assert!(validate_alias_name("bad name").is_err());
        assert!(validate_alias_name("").is_err());
    }

    #[test]
    fn alias_config_roundtrip() {
        let dir = temp_dir("aliases");
        let file = dir.join("aliases.toml");
        let _guard = EnvGuard::set("MODALRS_ALIAS_PATH", file.to_string_lossy().as_ref());

        let mut config = AliasConfig::default();
        config.aliases.insert(
            "vols".to_string(),
            vec!["volume".to_string(), "list".to_string()],
        );
        store_aliases(&config).expect("store aliases");

        let loaded = load_aliases().expect("load aliases");
        assert_eq!(loaded.aliases.get("vols").unwrap(), &vec!["volume", "list"]);

        let path = alias_config_path().expect("alias path");
        assert_eq!(path, file);
    }

    #[test]
    fn builds_alias_invocation_with_env() {
        let argv = build_alias_invocation(
            &["volume".to_string(), "list".to_string()],
            &["--json".to_string()],
            Some("dev"),
        )
        .expect("build argv");

        assert_eq!(argv[0], "modalrs");
        assert_eq!(argv[1], "--env");
        assert_eq!(argv[2], "dev");
        assert_eq!(argv[3], "volume");
        assert_eq!(argv[4], "list");
        assert_eq!(argv[5], "--json");
    }

    #[test]
    fn does_not_inject_env_when_present() {
        let argv = build_alias_invocation(
            &[
                "--env".to_string(),
                "prod".to_string(),
                "volume".to_string(),
            ],
            &[],
            Some("dev"),
        )
        .expect("build argv");

        assert_eq!(argv[0], "modalrs");
        assert_eq!(argv[1], "--env");
        assert_eq!(argv[2], "prod");
    }
}
