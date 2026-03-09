use std::env;
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};
use modal_rs::ModalClient;
use serde_json::Value;
use uuid::Uuid;

const STORAGE_TEST_APP_ENV: &str = "MODALRS_CLI_STORAGE_TEST_APP";
const STORAGE_TEST_IMAGE_ID_ENV: &str = "MODALRS_CLI_STORAGE_TEST_IMAGE_ID";

#[tokio::test]
#[ignore = "requires live Modal credentials for volume roundtrip validation"]
async fn volume_roundtrip_cli() -> Result<()> {
    let modalrs_bin = modalrs_bin()?;
    let volume_name = format!("modalrs-cli-volume-{}", Uuid::new_v4().simple());
    let remote_root = "/roundtrip";
    let local_root = temp_dir("volume");
    let upload_file = local_root.join("hello.txt");
    fs::write(&upload_file, b"hello-volume")?;
    let download_dir = local_root.join("download");
    let download_zip = local_root.join("download.zip");

    let mut created_volume = false;
    let test_result = async {
        run_modalrs(
            &modalrs_bin,
            &["--color", "never", "volume", "create", &volume_name],
        )?;
        created_volume = true;

        run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "volume",
                "put",
                &volume_name,
                upload_file
                    .to_str()
                    .ok_or_else(|| anyhow!("upload path is not valid UTF-8"))?,
                &format!("{remote_root}/hello.txt"),
                "--force",
            ],
        )?;

        let ls_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "volume",
                "ls",
                &volume_name,
                remote_root,
            ],
        )?;
        assert!(
            ls_output.contains("hello.txt"),
            "expected listed file in output: {ls_output:?}"
        );

        run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "volume",
                "get",
                &volume_name,
                remote_root,
                download_dir
                    .to_str()
                    .ok_or_else(|| anyhow!("download path is not valid UTF-8"))?,
                "--force",
            ],
        )?;
        assert_eq!(fs::read(download_dir.join("hello.txt"))?, b"hello-volume");

        run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "volume",
                "get",
                &volume_name,
                remote_root,
                download_zip
                    .to_str()
                    .ok_or_else(|| anyhow!("zip path is not valid UTF-8"))?,
                "--zip",
                "--force",
            ],
        )?;
        assert_zip_entry(&download_zip, "hello.txt", b"hello-volume")?;

        run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "volume",
                "rm",
                &volume_name,
                remote_root,
                "--recursive",
            ],
        )?;

        Ok::<(), anyhow::Error>(())
    }
    .await;

    if created_volume {
        let _ = run_modalrs(
            &modalrs_bin,
            &["--color", "never", "volume", "delete", &volume_name],
        );
    }
    let _ = fs::remove_dir_all(&local_root);
    test_result
}

#[tokio::test]
#[ignore = "requires live Modal credentials for nfs roundtrip validation"]
async fn nfs_roundtrip_cli() -> Result<()> {
    let modalrs_bin = modalrs_bin()?;
    let nfs_name = format!("modalrs-cli-nfs-{}", Uuid::new_v4().simple());
    let remote_root = "/roundtrip";
    let local_root = temp_dir("nfs");
    let upload_file = local_root.join("hello.txt");
    fs::write(&upload_file, b"hello-nfs")?;
    let download_dir = local_root.join("download");
    let download_zip = local_root.join("download.zip");

    let mut created_nfs = false;
    let test_result = async {
        run_modalrs(
            &modalrs_bin,
            &["--color", "never", "nfs", "create", &nfs_name],
        )?;
        created_nfs = true;

        run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "nfs",
                "put",
                &nfs_name,
                upload_file
                    .to_str()
                    .ok_or_else(|| anyhow!("upload path is not valid UTF-8"))?,
                &format!("{remote_root}/hello.txt"),
            ],
        )?;

        let ls_output = run_modalrs(
            &modalrs_bin,
            &["--color", "never", "nfs", "ls", &nfs_name, remote_root],
        )?;
        assert!(
            ls_output.contains("hello.txt"),
            "expected listed file in output: {ls_output:?}"
        );

        run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "nfs",
                "get",
                &nfs_name,
                remote_root,
                download_dir
                    .to_str()
                    .ok_or_else(|| anyhow!("download path is not valid UTF-8"))?,
                "--force",
            ],
        )?;
        assert_eq!(fs::read(download_dir.join("hello.txt"))?, b"hello-nfs");

        run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "nfs",
                "get",
                &nfs_name,
                remote_root,
                download_zip
                    .to_str()
                    .ok_or_else(|| anyhow!("zip path is not valid UTF-8"))?,
                "--zip",
                "--force",
            ],
        )?;
        assert_zip_entry(&download_zip, "hello.txt", b"hello-nfs")?;

        run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "nfs",
                "rm",
                &nfs_name,
                remote_root,
                "--recursive",
            ],
        )?;

        Ok::<(), anyhow::Error>(())
    }
    .await;

    if created_nfs {
        let _ = run_modalrs(
            &modalrs_bin,
            &["--color", "never", "nfs", "delete", &nfs_name],
        );
    }
    let _ = fs::remove_dir_all(&local_root);
    test_result
}

#[tokio::test]
#[ignore = "requires live Modal credentials, app fixture, and image id for sandbox fs validation"]
async fn sandbox_fs_roundtrip_cli() -> Result<()> {
    let modalrs_bin = modalrs_bin()?;
    let app_name = test_app_name(&modalrs_bin)?;
    let image_id = test_image_id()?;
    let sandbox_name = format!("modalrs-cli-fs-{}", Uuid::new_v4().simple());
    let remote_root = "/tmp/modalrs-storage-roundtrip";
    let local_root = temp_dir("sandbox");
    let upload_file = local_root.join("hello.txt");
    fs::write(&upload_file, b"hello-sandbox")?;
    let download_dir = local_root.join("download");
    let download_zip = local_root.join("download.zip");

    let mut sandbox_id = None;
    let test_result = async {
        let create_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "sandbox",
                "create",
                "--app",
                &app_name,
                "--image-id",
                &image_id,
                "--name",
                &sandbox_name,
            ],
        )?;
        let created_id = parse_created_sandbox_id(&create_output)?;
        sandbox_id = Some(created_id.clone());

        run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "sandbox",
                "fs",
                "mkdir",
                &created_id,
                remote_root,
                "--parents",
            ],
        )?;

        run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "sandbox",
                "fs",
                "put",
                &created_id,
                upload_file
                    .to_str()
                    .ok_or_else(|| anyhow!("upload path is not valid UTF-8"))?,
                &format!("{remote_root}/hello.txt"),
                "--force",
            ],
        )?;

        let ls_output = run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "sandbox",
                "fs",
                "ls",
                &created_id,
                remote_root,
            ],
        )?;
        assert!(
            ls_output.contains("hello.txt"),
            "expected listed file in output: {ls_output:?}"
        );

        run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "sandbox",
                "fs",
                "get",
                &created_id,
                remote_root,
                download_dir
                    .to_str()
                    .ok_or_else(|| anyhow!("download path is not valid UTF-8"))?,
                "--force",
            ],
        )?;
        assert_eq!(fs::read(download_dir.join("hello.txt"))?, b"hello-sandbox");

        run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "sandbox",
                "fs",
                "get",
                &created_id,
                remote_root,
                download_zip
                    .to_str()
                    .ok_or_else(|| anyhow!("zip path is not valid UTF-8"))?,
                "--zip",
                "--force",
            ],
        )?;
        assert_zip_entry(&download_zip, "hello.txt", b"hello-sandbox")?;

        run_modalrs(
            &modalrs_bin,
            &[
                "--color",
                "never",
                "sandbox",
                "fs",
                "rm",
                &created_id,
                remote_root,
                "--recursive",
            ],
        )?;

        Ok::<(), anyhow::Error>(())
    }
    .await;

    if let Some(sandbox_id) = sandbox_id.as_deref() {
        cleanup_sandbox(&modalrs_bin, sandbox_id).await?;
    }
    let _ = fs::remove_dir_all(&local_root);
    test_result
}

fn modalrs_bin() -> Result<PathBuf> {
    Ok(PathBuf::from(env!("CARGO_BIN_EXE_modalrs")))
}

fn test_app_name(modalrs_bin: &PathBuf) -> Result<String> {
    if let Ok(app_name) = env::var(STORAGE_TEST_APP_ENV) {
        let value = app_name.trim().to_string();
        if value.is_empty() {
            bail!("{STORAGE_TEST_APP_ENV} cannot be empty");
        }
        return Ok(value);
    }

    let output = run_modalrs(modalrs_bin, &["--color", "never", "app", "list", "--json"])?;
    let payload: Value =
        serde_json::from_str(&output).context("failed to parse `modalrs app list --json`")?;
    let apps = payload
        .as_array()
        .ok_or_else(|| anyhow!("expected an array from app list"))?;
    let first = apps
        .first()
        .and_then(|item| item.get("name"))
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| {
            anyhow!(
                "no apps returned by `modalrs app list --json`; set {STORAGE_TEST_APP_ENV} to an existing app"
            )
        })?;
    Ok(first.to_string())
}

fn test_image_id() -> Result<String> {
    if let Ok(image_id) = env::var(STORAGE_TEST_IMAGE_ID_ENV) {
        let value = image_id.trim().to_string();
        if value.is_empty() {
            bail!("{STORAGE_TEST_IMAGE_ID_ENV} cannot be empty");
        }
        return Ok(value);
    }

    let output = Command::new("agpy")
        .args(["i", "id", "--codex"])
        .output()
        .context("failed to run `agpy i id --codex`")?;
    if !output.status.success() {
        bail!(
            "`agpy i id --codex` failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let payload: Value = serde_json::from_slice(&output.stdout)
        .context("failed to parse JSON from `agpy i id --codex`")?;
    payload
        .get("image_id")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(ToOwned::to_owned)
        .ok_or_else(|| anyhow!("`agpy i id --codex` did not return image_id"))
}

async fn cleanup_sandbox(modalrs_bin: &PathBuf, sandbox_id: &str) -> Result<()> {
    let cli_cleanup = run_modalrs(
        modalrs_bin,
        &["--color", "never", "sandbox", "terminate", sandbox_id],
    );
    if cli_cleanup.is_ok() {
        return Ok(());
    }

    let mut client = ModalClient::connect().await?;
    let sandbox = client.sandbox().from_id(sandbox_id).await?;
    sandbox.terminate(&mut client).await?;
    Ok(())
}

fn run_modalrs(modalrs_bin: &PathBuf, args: &[&str]) -> Result<String> {
    let output = Command::new(modalrs_bin)
        .args(args)
        .output()
        .with_context(|| format!("failed to run `{}`", command_string(modalrs_bin, args)))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if !output.status.success() {
        bail!(
            "`{}` failed with status {}.\nstdout:\n{}\nstderr:\n{}",
            command_string(modalrs_bin, args),
            output
                .status
                .code()
                .map(|code| code.to_string())
                .unwrap_or_else(|| "signal".to_string()),
            stdout.trim(),
            stderr.trim()
        );
    }
    Ok(stdout)
}

fn parse_created_sandbox_id(stdout: &str) -> Result<String> {
    stdout
        .split_whitespace()
        .find(|token| token.starts_with("sb-"))
        .map(ToOwned::to_owned)
        .ok_or_else(|| anyhow!("could not parse sandbox ID from output: {:?}", stdout))
}

fn assert_zip_entry(path: &PathBuf, entry_name: &str, expected: &[u8]) -> Result<()> {
    let file =
        fs::File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .with_context(|| format!("failed to parse zip archive {}", path.display()))?;
    let mut entry = archive
        .by_name(entry_name)
        .with_context(|| format!("missing zip entry {entry_name}"))?;
    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes)?;
    if bytes != expected {
        bail!("zip entry {entry_name} did not match expected bytes");
    }
    Ok(())
}

fn command_string(modalrs_bin: &PathBuf, args: &[&str]) -> String {
    format!("{} {}", modalrs_bin.display(), args.join(" "))
}

fn temp_dir(prefix: &str) -> PathBuf {
    let path = env::temp_dir().join(format!("modalrs-cli-{prefix}-{}", Uuid::new_v4()));
    fs::create_dir_all(&path).unwrap();
    path
}
