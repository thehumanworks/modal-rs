use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SandboxInfo {
    pub id: String,
    pub image_type: String, // "codex" or "claude"
    pub created_at: DateTime<Utc>,
    pub status: String,
}

#[derive(Debug, Serialize, Deserialize, Default)]
pub struct ProjectState {
    pub sandboxes: Vec<SandboxInfo>,
}

impl ProjectState {
    fn state_file(project_path: &Path) -> PathBuf {
        project_path.join(".asi").join("state.json")
    }

    pub fn load(project_path: &Path) -> Result<Self> {
        let path = Self::state_file(project_path);
        if path.exists() {
            let content = fs::read_to_string(path)?;
            Ok(serde_json::from_str(&content)?)
        } else {
            Ok(Self::default())
        }
    }

    pub fn save(&self, project_path: &Path) -> Result<()> {
        let dir = project_path.join(".asi");
        if !dir.exists() {
            fs::create_dir_all(&dir)?;
        }
        let path = Self::state_file(project_path);
        let content = serde_json::to_string_pretty(self)?;
        fs::write(path, content)?;
        Ok(())
    }

    pub fn add_sandbox(&mut self, info: SandboxInfo) {
        self.sandboxes.push(info);
    }
}
