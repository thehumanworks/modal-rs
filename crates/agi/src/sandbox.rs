use modal_rs::{
    App, Image, ModalClient, Sandbox, SandboxListOptions, SandboxOptions, SecretFromNameOptions,
    VolumeFromNameOptions,
};

pub struct SandboxService<'m> {
    client: &'m mut ModalClient,
}

impl<'m> SandboxService<'m> {
    pub fn new(client: &'m mut ModalClient) -> Self {
        Self { client }
    }

    pub async fn create_or_get_sandbox(
        &mut self,
        sandbox_id: Option<&str>,
        app: &App,
        image: &Image,
        options: Option<SandboxOptions>,
    ) -> anyhow::Result<Sandbox> {
        if let Some(sandbox_id) = sandbox_id {
            let sandbox = self.client.sandbox().from_id(sandbox_id).await?;
            return Ok(sandbox);
        }

        if let Some(options) = options {
            let sandbox = self.client.sandbox().create(app, image, options).await?;
            return Ok(sandbox);
        }

        let codex_config_volume = self
            .client
            .volumes()
            .from_name(
                "dot-codex",
                &app.environment,
                VolumeFromNameOptions::default(),
            )
            .await?;

        let options = SandboxOptions::default()
            .with_timeout(86400)
            .with_idle_timeout(7200)
            .with_encrypted_ports(vec![3000, 4093, 5173, 8000, 8080])
            .with_unencrypted_ports(vec![22])
            .with_secrets(vec![
                self.client
                    .secrets()
                    .from_name("github", "main", SecretFromNameOptions::default())
                    .await?,
            ])
            .with_volume(&codex_config_volume, "/root/.codex")
            .with_workdir("/workspace");

        let sandbox = self.client.sandbox().create(app, image, options).await?;
        Ok(sandbox)
    }

    pub async fn terminate_sandboxes(
        &mut self,
        id: Option<&str>,
        app: &App,
        all: bool,
    ) -> anyhow::Result<()> {
        if all {
            let sandboxes = self
                .client
                .sandbox()
                .list(SandboxListOptions {
                    app_id: Some(app.id.clone()),
                    environment_name: Some(app.environment.clone()),
                    include_finished: false,
                    before_timestamp: None,
                    tags: Vec::new(),
                })
                .await?;
            for sandbox_info in sandboxes {
                let sandbox = self.client.sandbox().from_id(&sandbox_info.id).await?;
                sandbox.terminate(&mut self.client).await?;
            }
        } else if id.is_none() {
            return Err(anyhow::anyhow!("sandbox id is required"));
        } else {
            let sandbox = self.client.sandbox().from_id(&id.unwrap()).await?;
            sandbox.terminate(&mut self.client).await?;
        }
        Ok(())
    }
}
