use std::fmt::Display;

use modal_rs::{
    ModalClient, Sandbox, SandboxExecExitStatus, SandboxExecOptions, SandboxExecStream,
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CodexModel {
    #[default]
    Gpt53CodexSpark,
    Gpt53,
}

impl Display for CodexModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CodexModel::Gpt53CodexSpark => write!(f, "gpt-5.3-codex-spark"),
            CodexModel::Gpt53 => write!(f, "gpt-5.3-codex"),
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CodexReasoningEffort {
    Low,
    Medium,
    High,
    #[default]
    Xhigh,
}

impl Display for CodexReasoningEffort {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CodexReasoningEffort::Low => write!(f, "low"),
            CodexReasoningEffort::Medium => write!(f, "medium"),
            CodexReasoningEffort::High => write!(f, "high"),
            CodexReasoningEffort::Xhigh => write!(f, "xhigh"),
        }
    }
}

pub struct CodexCommand {
    prompt: String,
    developer_instructions: Option<String>,
    model: CodexModel,
    reasoning_effort: CodexReasoningEffort,
    output_json: bool,
    continue_last_session: bool,
}

impl CodexCommand {
    pub fn new(prompt: String) -> Self {
        Self {
            prompt,
            developer_instructions: None,
            model: CodexModel::default(),
            reasoning_effort: CodexReasoningEffort::default(),
            output_json: false,
            continue_last_session: false,
        }
    }

    pub fn with_developer_instructions(mut self, developer_instructions: String) -> Self {
        self.developer_instructions = Some(developer_instructions);
        self
    }

    pub fn with_model(mut self, model: CodexModel) -> Self {
        self.model = model;
        self
    }

    pub fn with_reasoning_effort(mut self, reasoning_effort: CodexReasoningEffort) -> Self {
        self.reasoning_effort = reasoning_effort;
        self
    }

    pub fn with_output_json(mut self, output_json: bool) -> Self {
        self.output_json = output_json;
        self
    }

    pub fn with_continue_last_session(mut self, continue_last_session: bool) -> Self {
        self.continue_last_session = continue_last_session;
        self
    }

    pub fn build(&self) -> Vec<String> {
        let mut command = vec![
            "codex".to_string(),
            "exec".to_string(),
            "--skip-git-repo-check".to_string(),
            "--dangerously-bypass-approvals-and-sandbox".to_string(),
            "--model".to_string(),
            self.model.to_string(),
            format!(
                "-c=model_reasoning_effort={}",
                self.reasoning_effort.to_string()
            ),
        ];

        if let Some(developer_instructions) = self.developer_instructions.as_ref() {
            command.extend_from_slice(&[
                "-c".to_string(),
                format!("developer_instructions={}", developer_instructions),
            ]);
            command.push(developer_instructions.clone());
        }

        if self.output_json {
            command.push("--json".to_string());
        }

        command.push(self.prompt.clone());

        if self.continue_last_session {
            command.extend_from_slice(&["resume".to_string(), "--last".to_string()]);
        }

        command
    }
}

pub async fn exec(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    command: &CodexCommand,
) -> anyhow::Result<String> {
    let command = command.build();
    let result = sandbox
        .exec(client, SandboxExecOptions::new(command))
        .await?;
    if result.exit_status.is_success() {
        Ok(String::from_utf8_lossy(&result.stdout.unwrap_or_default()).to_string())
    } else {
        Err(anyhow::anyhow!(
            "Failed to execute codex: {:?}",
            String::from_utf8_lossy(&result.stderr.unwrap_or_default())
        ))
    }
}

pub async fn exec_to_stdio(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    command: &CodexCommand,
) -> anyhow::Result<SandboxExecExitStatus> {
    let command = command.build();
    let result = sandbox
        .exec(client, SandboxExecOptions::new(command))
        .await?;
    let exit_status = result.exit_status.clone();
    crate::sandbox::write_exec_result_to_stdio(&result)?;
    Ok(exit_status)
}

pub async fn stream(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    command: &CodexCommand,
) -> anyhow::Result<SandboxExecStream> {
    let command = command.build();
    let result = sandbox
        .exec_stream(client, SandboxExecOptions::new(command))
        .await?;
    Ok(result)
}

pub async fn stream_to_stdio(
    client: &mut ModalClient,
    sandbox: &Sandbox,
    command: &CodexCommand,
) -> anyhow::Result<SandboxExecExitStatus> {
    let mut exec = stream(client, sandbox, command).await?;
    crate::sandbox::drain_exec_stream_to_stdio(&mut exec).await
}
