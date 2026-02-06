use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::bail;
use clap::{Parser, ValueEnum};
use modal_rs::{
    App, AppOptions, DictCreateOptions, Image, ModalClient, Sandbox, SandboxExecOptions,
    SandboxOptions, SecretFromNameOptions, Volume, VolumeFromNameOptions, VolumeFsVersion,
    enable_output,
};
use serde::Deserialize;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// 1. Config file structs
// ---------------------------------------------------------------------------

/// Top-level config deserialized from `.agents/asi/config.toml`.
#[derive(Debug, Default, Deserialize)]
struct AsiConfig {
    #[serde(default)]
    sandbox: SandboxConfig,
}

#[derive(Debug, Default, Deserialize)]
struct SandboxConfig {
    image_id: Option<String>,
    app_name: Option<String>,
    environment: Option<String>,
    workdir: Option<String>,
    timeout: Option<u32>,
    idle_timeout: Option<u32>,
    source: Option<SourceStrategy>,
    include_local_changes: Option<bool>,
    #[serde(default)]
    agents: Option<AgentsConfig>,
}

#[derive(Debug, Default, Deserialize)]
struct AgentsConfig {
    codex: Option<AgentConfig>,
    claude: Option<AgentConfig>,
}

#[derive(Debug, Default, Deserialize)]
struct AgentConfig {
    count: Option<usize>,
}

#[derive(Debug, Clone, Copy, Deserialize, ValueEnum, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum SourceStrategy {
    /// Clone from git remote, apply local patches.
    GitClone,
    /// Walk CWD and upload files via sandbox filesystem.
    UploadCwd,
    /// Don't sync any code into the sandbox.
    None,
}

/// Load config from the given path. Returns `AsiConfig::default()` when the
/// file does not exist; returns an error only on parse failures.
fn load_config(path: &Path) -> anyhow::Result<AsiConfig> {
    match std::fs::read_to_string(path) {
        Ok(contents) => {
            let config: AsiConfig = toml::from_str(&contents)?;
            Ok(config)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(AsiConfig::default()),
        Err(e) => Err(e.into()),
    }
}

// ---------------------------------------------------------------------------
// 2. Clap CLI
// ---------------------------------------------------------------------------

#[derive(Parser, Debug)]
#[command(name = "asi", about = "Provision Modal sandboxes for AI agents")]
struct Cli {
    /// Number of Codex sandboxes to create.
    #[arg(long)]
    codex: Option<usize>,

    /// Number of Claude Code sandboxes to create.
    #[arg(long)]
    claude: Option<usize>,

    /// Source strategy for code delivery.
    #[arg(long, value_enum)]
    source: Option<SourceStrategy>,

    /// Exclude local uncommitted/unpushed changes (only meaningful with git-clone).
    #[arg(long)]
    no_local_changes: bool,

    /// Override image ID.
    #[arg(long)]
    image: Option<String>,

    /// Path to config file.
    #[arg(long, default_value = ".agents/asi/config.toml")]
    config: PathBuf,
}

// ---------------------------------------------------------------------------
// Resolved configuration (CLI > config > defaults)
// ---------------------------------------------------------------------------

struct ResolvedConfig {
    image_id: Option<String>,
    app_name: String,
    environment: String,
    workdir: String,
    timeout: u32,
    idle_timeout: u32,
    source: SourceStrategy,
    include_local_changes: bool,
    codex_count: usize,
    claude_count: usize,
}

impl ResolvedConfig {
    fn from_cli_and_config(cli: &Cli, cfg: &AsiConfig) -> Self {
        let sc = &cfg.sandbox;
        Self {
            image_id: match &cli.image {
                Some(image) => Some(image.clone()),
                None => sc.image_id.clone(),
            },
            app_name: sc.app_name.clone().unwrap_or_else(|| "asi".to_string()),
            environment: sc.environment.clone().unwrap_or_else(|| "main".to_string()),
            workdir: sc.workdir.clone().unwrap_or_else(|| "/workdir".to_string()),
            timeout: sc.timeout.unwrap_or(86400),
            idle_timeout: sc.idle_timeout.unwrap_or(86400),
            source: cli.source.or(sc.source).unwrap_or(SourceStrategy::GitClone),
            include_local_changes: if cli.no_local_changes {
                false
            } else {
                sc.include_local_changes.unwrap_or(true)
            },
            codex_count: cli
                .codex
                .or_else(|| sc.agents.as_ref()?.codex.as_ref()?.count)
                .unwrap_or(0),
            claude_count: cli
                .claude
                .or_else(|| sc.agents.as_ref()?.claude.as_ref()?.count)
                .unwrap_or(0),
        }
    }
}

// ---------------------------------------------------------------------------
// 3. Local git state detection
// ---------------------------------------------------------------------------

struct LocalRepoState {
    remote_url: String,
    branch: String,
    user_name: String,
    user_email: String,
    dirty_patch: Option<Vec<u8>>,
    ahead_patches: Option<Vec<u8>>,
}

/// Run a git command in `cwd` and return trimmed stdout, or `None` on failure.
fn git_output(cwd: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Detect local git repo state. Returns `None` if not inside a git repo or if
/// essential info (remote URL, branch) cannot be determined.
fn detect_repo_state(cwd: &Path, include_local_changes: bool) -> Option<LocalRepoState> {
    // Confirm we are inside a git work tree.
    let is_git = git_output(cwd, &["rev-parse", "--is-inside-work-tree"])?;
    if is_git != "true" {
        return None;
    }

    let remote_url = git_output(cwd, &["remote", "get-url", "origin"])?;
    if remote_url.is_empty() {
        return None;
    }

    let branch = git_output(cwd, &["branch", "--show-current"]).unwrap_or_default();
    if branch.is_empty() {
        return None; // detached HEAD -- not supported for clone-by-branch
    }

    // User identity (fallback chain mirrors modalrs).
    let user_name = git_output(cwd, &["config", "user.name"])
        .or_else(|| std::env::var("GIT_AUTHOR_NAME").ok())
        .or_else(|| std::env::var("GIT_COMMITTER_NAME").ok())
        .or_else(|| std::env::var("USER").ok())
        .unwrap_or_else(|| "asi".to_string());

    let user_email = git_output(cwd, &["config", "user.email"])
        .or_else(|| std::env::var("GIT_AUTHOR_EMAIL").ok())
        .or_else(|| std::env::var("GIT_COMMITTER_EMAIL").ok())
        .unwrap_or_else(|| "asi@local".to_string());

    let (dirty_patch, ahead_patches) = if include_local_changes {
        // Uncommitted changes (staged + unstaged).
        let dirty = Command::new("git")
            .args(["diff", "HEAD"])
            .current_dir(cwd)
            .output()
            .ok()
            .and_then(|o| {
                if o.status.success() && !o.stdout.is_empty() {
                    Some(o.stdout)
                } else {
                    None
                }
            });

        // Commits ahead of upstream.
        let ahead = git_output(cwd, &["rev-list", "--count", "@{upstream}..HEAD"])
            .and_then(|count_str| count_str.parse::<u32>().ok())
            .and_then(|count| {
                if count == 0 {
                    return None;
                }
                let output = Command::new("git")
                    .args(["format-patch", "--stdout", "@{upstream}..HEAD"])
                    .current_dir(cwd)
                    .output()
                    .ok()?;
                if output.status.success() && !output.stdout.is_empty() {
                    Some(output.stdout)
                } else {
                    None
                }
            });

        (dirty, ahead)
    } else {
        (None, None)
    };

    Some(LocalRepoState {
        remote_url,
        branch,
        user_name,
        user_email,
        dirty_patch,
        ahead_patches,
    })
}

macro_rules! modal_secret {
    ($name:tt, $client:ident, $environment:ident, $keys:expr) => {
        $client.secrets().from_name(
            $name,
            $environment,
            SecretFromNameOptions {
                required_keys: $keys,
            },
        )
    };
}

// ---------------------------------------------------------------------------
// 4. Script generation
// ---------------------------------------------------------------------------

/// Generate a single bash script that configures git and clones the repo.
fn generate_setup_script(repo: &LocalRepoState, workdir: &str, has_github_token: bool) -> String {
    let mut script = String::from("#!/bin/bash\nset -euo pipefail\n\n");

    // Git identity.
    script.push_str(&format!(
        "git config --global user.name '{}'\n",
        repo.user_name.replace('\'', "'\\''")
    ));
    script.push_str(&format!(
        "git config --global user.email '{}'\n",
        repo.user_email.replace('\'', "'\\''")
    ));
    script.push_str("git config --global safe.directory '*'\n\n");

    // Credential helper for private repos (only when GITHUB_TOKEN is available).
    if has_github_token {
        script.push_str(
            "git config --global credential.https://github.com.helper \\\n  \
             '!f() { echo username=x-access-token; echo \"password=$GITHUB_TOKEN\"; }; f'\n",
        );
        script.push_str("git config --global url.https://github.com/.insteadOf git@github.com:\n");
        script.push_str(
            "git config --global url.https://github.com/.insteadOf ssh://git@github.com/\n\n",
        );
    }

    // Clone.
    script.push_str(&format!(
        "git clone --single-branch --branch '{}' '{}' '{}'\n",
        repo.branch.replace('\'', "'\\''"),
        repo.remote_url.replace('\'', "'\\''"),
        workdir.replace('\'', "'\\''"),
    ));

    script
}

/// Generate a bash script that applies ahead and/or dirty patches.
fn generate_patch_script(workdir: &str, has_ahead: bool, has_dirty: bool) -> String {
    let mut script = String::from("#!/bin/bash\nset -euo pipefail\n\n");
    script.push_str(&format!("cd '{}'\n\n", workdir.replace('\'', "'\\''")));

    if has_ahead {
        script.push_str(
            "# Apply unpushed commits\n\
             if [ -f /tmp/ahead.patch ]; then\n    \
             git am /tmp/ahead.patch\n\
             fi\n\n",
        );
    }

    if has_dirty {
        script.push_str(
            "# Apply uncommitted changes\n\
             if [ -f /tmp/dirty.patch ]; then\n    \
             git apply /tmp/dirty.patch\n\
             fi\n",
        );
    }

    script
}

// ---------------------------------------------------------------------------
// 5. Background sandbox setup: git clone + patch
// ---------------------------------------------------------------------------

/// Write `data` to `remote_path` inside the sandbox via its filesystem API.
async fn write_file_to_sandbox(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    remote_path: &str,
    data: &[u8],
) -> anyhow::Result<()> {
    let mut fs = sandbox.filesystem(client).await?;
    let mut file = fs.open(remote_path, "w+").await?;
    file.write(data).await?;
    file.flush().await?;
    file.close().await?;
    Ok(())
}

/// Clone the repo inside the sandbox, then apply patches.
///
/// Assumes `$GITHUB_TOKEN` is already available in the sandbox environment
/// (injected as a sandbox-level secret during creation) when private repo
/// access is needed.
async fn setup_sandbox_repo(
    mut client: ModalClient,
    sandbox: Sandbox,
    repo: &LocalRepoState,
    workdir: &str,
    has_github_token: bool,
) -> anyhow::Result<()> {
    // Write setup script.
    let setup_script = generate_setup_script(repo, workdir, has_github_token);
    write_file_to_sandbox(
        &mut client,
        &sandbox,
        "/tmp/setup.sh",
        setup_script.as_bytes(),
    )
    .await?;

    // Write patch files if present.
    let has_ahead = repo.ahead_patches.is_some();
    let has_dirty = repo.dirty_patch.is_some();

    if let Some(ref ahead) = repo.ahead_patches {
        write_file_to_sandbox(&mut client, &sandbox, "/tmp/ahead.patch", ahead).await?;
    }
    if let Some(ref dirty) = repo.dirty_patch {
        write_file_to_sandbox(&mut client, &sandbox, "/tmp/dirty.patch", dirty).await?;
    }

    // Execute setup script (git config + clone).
    // $GITHUB_TOKEN is available from the sandbox-level secret if present.
    let exec_opts = SandboxExecOptions::new(vec!["bash", "/tmp/setup.sh"]);
    let result = sandbox.exec(&mut client, exec_opts).await?;
    if !result.exit_status.is_success() {
        let stderr = result
            .stderr
            .map(|b| String::from_utf8_lossy(&b).to_string())
            .unwrap_or_default();
        bail!("setup.sh failed: {stderr}");
    }

    // Apply patches if any.
    if has_ahead || has_dirty {
        let patch_script = generate_patch_script(workdir, has_ahead, has_dirty);
        write_file_to_sandbox(
            &mut client,
            &sandbox,
            "/tmp/apply-patches.sh",
            patch_script.as_bytes(),
        )
        .await?;

        let patch_result = sandbox
            .exec(
                &mut client,
                SandboxExecOptions::new(vec!["bash", "/tmp/apply-patches.sh"]),
            )
            .await?;
        if !patch_result.exit_status.is_success() {
            let stderr = patch_result
                .stderr
                .map(|b| String::from_utf8_lossy(&b).to_string())
                .unwrap_or_default();
            eprintln!("Warning: patch application failed (repo left at clean clone): {stderr}");
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// 6. Background sandbox setup: upload CWD fallback
// ---------------------------------------------------------------------------

/// Walk CWD respecting `.gitignore` and upload all files into the sandbox.
async fn upload_cwd_to_sandbox(
    mut client: ModalClient,
    sandbox: Sandbox,
    cwd: PathBuf,
    workdir: String,
) -> anyhow::Result<()> {
    use ignore::WalkBuilder;
    use path_slash::PathBufExt;

    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    for result in WalkBuilder::new(&cwd).hidden(false).build() {
        let entry = match result {
            Ok(e) => e,
            Err(_) => continue,
        };
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let rel = entry.path().strip_prefix(&cwd).unwrap_or(entry.path());
        let remote_path = PathBuf::from(&workdir)
            .join(rel)
            .to_slash_lossy()
            .to_string();
        let data = match std::fs::read(entry.path()) {
            Ok(d) => d,
            Err(_) => continue,
        };
        entries.push((remote_path, data));
    }

    for (remote_path, data) in &entries {
        write_file_to_sandbox(&mut client, &sandbox, remote_path, data).await?;
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// 7. Agent-specific sandbox creation (kept from original)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum SandboxKind {
    Codex,
    ClaudeCode,
}

async fn login_from_local_codex_auth(
    client: &mut ModalClient,
    sandbox: &Sandbox,
) -> anyhow::Result<()> {
    #[allow(deprecated)]
    let local_codex_auth_file = std::env::home_dir()
        .ok_or_else(|| anyhow::anyhow!("HOME environment variable is not set"))?
        .join(".codex")
        .join("auth.json");
    let local_codex_auth_file_content = std::fs::read(local_codex_auth_file)?;
    write_file_to_sandbox(
        client,
        sandbox,
        "/root/.codex/auth.json",
        &local_codex_auth_file_content,
    )
    .await?;
    Ok(())
}

async fn create_workdir_volume(
    client: &mut ModalClient,
    app: &App,
    agent_harness: &str,
) -> anyhow::Result<Volume> {
    let cwd = std::env::current_dir()?;
    let cwd_str = cwd
        .components()
        .next_back()
        .ok_or_else(|| anyhow::anyhow!("Current directory is not a valid directory"))?
        .as_os_str()
        .to_string_lossy()
        .to_ascii_lowercase();
    let workdir_volume_name = format!("asi-{}-{}-{}", agent_harness, cwd_str, Uuid::new_v4());
    let workdir_volume = client
        .volumes()
        .from_name(
            &workdir_volume_name,
            &app.environment,
            VolumeFromNameOptions {
                create_if_missing: true,
                version: Some(VolumeFsVersion::V2),
            },
        )
        .await?;
    Ok(workdir_volume)
}

async fn create_claude_code_sandbox(
    client: &mut ModalClient,
    app: &App,
    image: Option<&Image>,
    resolved: &ResolvedConfig,
    name: &str,
) -> anyhow::Result<Sandbox> {
    let image_id = client
        .dicts()
        .from_name(
            "image-config",
            &app.environment,
            DictCreateOptions::default(),
        )
        .await?
        .get::<String>("claude_code")
        .await?
        .ok_or_else(|| anyhow::anyhow!("Image config for claude code not found"))?;
    let workdir_volume = create_workdir_volume(client, app, "claude").await?;

    let image = match image {
        Some(image) => image,
        None => &client.images().from_id(&image_id).await?,
    };

    let environment = app.environment.as_str();
    let claude_code_secret = modal_secret!(
        "claude-code",
        client,
        environment,
        vec!["CLAUDE_CODE_OAUTH_TOKEN".to_string()]
    )
    .await?;

    let github_secret = modal_secret!(
        "github",
        client,
        environment,
        vec!["GITHUB_TOKEN".to_string()]
    )
    .await?;

    let sandbox_options = SandboxOptions::default()
        .with_name(name)
        .with_unencrypted_ports(vec![22])
        .with_encrypted_ports(vec![3000, 4093, 5173, 8000, 8080, 8081])
        .with_env(HashMap::from_iter([(
            "IS_SANDBOX".to_string(),
            "1".to_string(),
        )]))
        .with_secrets(vec![claude_code_secret, github_secret])
        .with_timeout(resolved.timeout)
        .with_idle_timeout(resolved.idle_timeout)
        .with_volume(&workdir_volume, &resolved.workdir)
        .with_workdir(&resolved.workdir);

    let sandbox = client
        .sandboxes()
        .create(app, image, sandbox_options)
        .await?;
    Ok(sandbox)
}

async fn create_codex_sandbox(
    client: &mut ModalClient,
    app: &App,
    image: Option<&Image>,
    resolved: &ResolvedConfig,
    name: &str,
) -> anyhow::Result<Sandbox> {
    let image_id = client
        .dicts()
        .from_name(
            "image-config",
            &app.environment,
            DictCreateOptions::default(),
        )
        .await?
        .get::<String>("codex")
        .await?
        .ok_or_else(|| anyhow::anyhow!("Image config for codex not found"))?;
    let workdir_volume = create_workdir_volume(client, app, "codex").await?;

    let image = match image {
        Some(image) => image,
        None => &client.images().from_id(&image_id).await?,
    };

    let environment = app.environment.as_str();
    let github_secret = modal_secret!(
        "github",
        client,
        environment,
        vec!["GITHUB_TOKEN".to_string()]
    )
    .await?;
    let sandbox_options = SandboxOptions::default()
        .with_name(name)
        .with_unencrypted_ports(vec![22])
        .with_encrypted_ports(vec![3000, 4093, 5173, 8000, 8080, 8081])
        .with_secrets(vec![github_secret])
        .with_timeout(resolved.timeout)
        .with_idle_timeout(resolved.idle_timeout)
        .with_volume(&workdir_volume, &resolved.workdir)
        .with_workdir(&resolved.workdir);

    let sandbox = client
        .sandboxes()
        .create(app, image, sandbox_options)
        .await?;
    login_from_local_codex_auth(client, &sandbox).await?;
    Ok(sandbox)
}

impl SandboxKind {
    fn label(&self) -> &'static str {
        match self {
            SandboxKind::Codex => "codex",
            SandboxKind::ClaudeCode => "claude",
        }
    }
}

async fn create_sandbox(
    kind: SandboxKind,
    client: &mut ModalClient,
    app: &App,
    image: Option<&Image>,
    resolved: &ResolvedConfig,
    name: &str,
) -> anyhow::Result<Sandbox> {
    match kind {
        SandboxKind::Codex => create_codex_sandbox(client, app, image, resolved, name).await,
        SandboxKind::ClaudeCode => {
            create_claude_code_sandbox(client, app, image, resolved, name).await
        }
    }
}

async fn create_many_sandboxes(
    client: &mut ModalClient,
    app: &App,
    image: Option<&Image>,
    batches: &[(SandboxKind, usize)],
    resolved: &ResolvedConfig,
) -> anyhow::Result<Vec<Sandbox>> {
    let futs: Vec<_> = batches
        .iter()
        .flat_map(|&(kind, count)| {
            let client = &*client;
            (0..count).enumerate().map(move |(i, _)| {
                let mut client = client.clone();
                let app = app.clone();
                let image = image.cloned();
                let name = format!("asi-{}-{}", kind.label(), i);
                async move {
                    create_sandbox(kind, &mut client, &app, image.as_ref(), resolved, &name).await
                }
            })
        })
        .collect();
    let results = futures_util::future::join_all(futs).await;
    results.into_iter().collect()
}

// ---------------------------------------------------------------------------
// 8. Main
// ---------------------------------------------------------------------------

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _guard = enable_output();
    let cli = Cli::parse();

    // Load config file (missing file is fine, parse errors are fatal).
    let config = load_config(&cli.config)?;
    let resolved = ResolvedConfig::from_cli_and_config(&cli, &config);

    if resolved.codex_count == 0 && resolved.claude_count == 0 {
        eprintln!("Nothing to do: both --codex and --claude counts are 0.");
        eprintln!("Specify counts via CLI flags or .agents/asi/config.toml");
        return Ok(());
    }

    let cwd = std::env::current_dir()?;

    // Detect repo state once (shared across all sandboxes).
    let repo_state: Option<LocalRepoState> = if resolved.source == SourceStrategy::GitClone {
        detect_repo_state(&cwd, resolved.include_local_changes)
    } else {
        None
    };

    // Connect to Modal.
    let mut client = ModalClient::connect().await?;
    let app = client
        .get_or_create_app(
            &resolved.app_name,
            &resolved.environment,
            AppOptions::create_if_missing(),
        )
        .await?;
    let image = match &resolved.image_id {
        Some(id) => Some(client.images().from_id(id).await?),
        None => None,
    };

    // Build batch spec.
    let mut batches: Vec<(SandboxKind, usize)> = Vec::new();
    if resolved.codex_count > 0 {
        batches.push((SandboxKind::Codex, resolved.codex_count));
    }
    if resolved.claude_count > 0 {
        batches.push((SandboxKind::ClaudeCode, resolved.claude_count));
    }

    // Create all sandboxes concurrently.
    let sandboxes =
        create_many_sandboxes(&mut client, &app, image.as_ref(), &batches, &resolved).await?;

    // Print IDs immediately -- user is unblocked.
    for sb in &sandboxes {
        println!("{}", sb.id());
    }

    // Spawn background setup per sandbox.
    let source = resolved.source;
    let workdir = resolved.workdir.clone();

    // Wrap repo_state in Arc so it can be shared across tasks.
    let repo_state = repo_state.map(std::sync::Arc::new);

    let handles: Vec<_> = sandboxes
        .iter()
        .map(|sb| {
            let setup_client = client.clone();
            let setup_sandbox = sb.clone();
            let workdir = workdir.clone();
            let cwd = cwd.clone();
            let repo_state = repo_state.clone();
            tokio::spawn(async move {
                let result = match source {
                    SourceStrategy::GitClone => {
                        if let Some(ref repo) = repo_state {
                            // The sandbox already has $GITHUB_TOKEN from its
                            // creation-time secrets, so we just tell the setup
                            // script whether to emit credential helper config.
                            setup_sandbox_repo(
                                setup_client,
                                setup_sandbox,
                                repo,
                                &workdir,
                                true, // github token is always injected at sandbox level
                            )
                            .await
                        } else {
                            // Not a git repo -- fall back to CWD upload.
                            eprintln!(
                                "Warning: not a git repo, falling back to CWD upload for {}",
                                setup_sandbox.id()
                            );
                            upload_cwd_to_sandbox(setup_client, setup_sandbox, cwd, workdir).await
                        }
                    }
                    SourceStrategy::UploadCwd => {
                        upload_cwd_to_sandbox(setup_client, setup_sandbox, cwd, workdir).await
                    }
                    SourceStrategy::None => Ok(()),
                };
                if let Err(ref e) = result {
                    eprintln!("Warning: background setup failed for sandbox: {e}");
                }
                result
            })
        })
        .collect();

    // Await all background tasks.
    let mut any_failed = false;
    for handle in handles {
        if let Err(e) = handle.await? {
            eprintln!("Setup error: {e}");
            any_failed = true;
        }
    }

    if any_failed {
        eprintln!("Some sandboxes failed setup (IDs were printed above).");
    } else {
        eprintln!("All sandboxes ready.");
    }

    Ok(())
}
