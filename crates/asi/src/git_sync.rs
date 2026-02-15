use modal_rs::{ModalClient, Sandbox, SandboxExecOptions, SecretFromNameOptions};

pub async fn git_clone(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    repo: &str,
    branch: Option<&str>,
    remote_path: Option<&str>,
) -> anyhow::Result<()> {
    let branch = branch.unwrap_or("main");
    let remote_path = remote_path.unwrap_or("/workdir");
    let mut filesystem = sandbox.filesystem(client).await?;
    let github_secret = client
        .secrets()
        .from_name(
            "github",
            "main",
            SecretFromNameOptions::default().with_required_keys(vec!["GITHUB_TOKEN".to_string()]),
        )
        .await?;
    filesystem.mkdir(remote_path, true).await?;
    sandbox
        .exec(
            client,
            SandboxExecOptions::new(vec![
                "git",
                "clone",
                "-b",
                branch,
                "--depth",
                "1",
                "--single-branch",
                repo,
            ])
            .with_workdir(remote_path)
            .with_secrets(vec![github_secret]),
        )
        .await?;

    Ok(())
}
