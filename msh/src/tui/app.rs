//! Application state for the msh TUI.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Debug, Clone)]
pub struct SandboxRow {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct VolumeRow {
    pub id: String,
    pub name: String,
    pub canonical_name: Option<String>,
}

#[derive(Debug)]
pub enum BackendEvent {
    SandboxesLoaded(Result<Vec<SandboxRow>, String>),
    VolumesLoaded(Result<Vec<VolumeRow>, String>),
    VolumeDeleted(Result<String, String>),
    VolumeDownloaded(Result<String, String>),
}

#[derive(Debug)]
pub enum AppCommand {
    RefreshSandboxes,
    RefreshVolumes,
    DeleteVolume {
        name: String,
    },
    DownloadVolume {
        name: String,
        remote_path: String,
        local_destination: Option<String>,
    },
}

#[derive(Debug)]
pub enum AppAction {
    EnterSandbox { id: String },
}

#[derive(Debug, Clone)]
pub enum ConfirmKind {
    DeleteVolume { name: String },
}

#[derive(Debug, Clone)]
pub enum TextKind {
    DownloadVolume { name: String },
}

#[derive(Debug, Clone)]
pub enum InputMode {
    Confirm {
        prompt: String,
        kind: ConfirmKind,
    },
    Text {
        prompt: String,
        buffer: String,
        kind: TextKind,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Screen {
    #[default]
    Dashboard,
    Sandboxes,
    Volumes,
    Logs,
    Help,
}

impl Screen {
    pub fn title(&self) -> &'static str {
        match self {
            Screen::Dashboard => "Dashboard",
            Screen::Sandboxes => "Sandboxes",
            Screen::Volumes => "Volumes",
            Screen::Logs => "Logs",
            Screen::Help => "Help",
        }
    }
}

#[derive(Debug)]
pub struct App {
    pub running: bool,
    pub screen: Screen,
    pub terminal_width: u16,
    pub terminal_height: u16,
    pub status_message: Option<String>,
    pub sandboxes: Vec<SandboxRow>,
    pub sandboxes_loading: bool,
    pub sandboxes_selected: Option<usize>,
    pub volumes: Vec<VolumeRow>,
    pub volumes_loading: bool,
    pub volumes_selected: Option<usize>,
    pub input: Option<InputMode>,
    pending_commands: Vec<AppCommand>,
    pending_action: Option<AppAction>,
}

impl Default for App {
    fn default() -> Self {
        Self {
            running: true,
            screen: Screen::Dashboard,
            terminal_width: 80,
            terminal_height: 24,
            status_message: None,
            sandboxes: Vec::new(),
            sandboxes_loading: false,
            sandboxes_selected: None,
            volumes: Vec::new(),
            volumes_loading: false,
            volumes_selected: None,
            input: None,
            pending_commands: Vec::new(),
            pending_action: None,
        }
    }
}

impl App {
    pub fn handle_key(&mut self, key: KeyEvent) {
        if self.handle_input(key) {
            return;
        }

        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('c') | KeyCode::Char('q') => {
                    self.running = false;
                }
                _ => {}
            }
            return;
        }

        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => {
                if self.screen == Screen::Help {
                    self.screen = Screen::Dashboard;
                } else {
                    self.running = false;
                }
            }
            KeyCode::Char('?') => {
                self.screen = Screen::Help;
            }
            KeyCode::Char('1') | KeyCode::Char('d') => {
                self.screen = Screen::Dashboard;
            }
            KeyCode::Char('2') | KeyCode::Char('s') => {
                self.screen = Screen::Sandboxes;
            }
            KeyCode::Char('3') | KeyCode::Char('v') => {
                self.screen = Screen::Volumes;
            }
            KeyCode::Char('4') | KeyCode::Char('l') => {
                self.screen = Screen::Logs;
            }
            _ => match self.screen {
                Screen::Sandboxes => self.handle_sandboxes_key(key),
                Screen::Volumes => self.handle_volumes_key(key),
                _ => {}
            },
        }
    }

    pub fn resize(&mut self, width: u16, height: u16) {
        self.terminal_width = width;
        self.terminal_height = height;
    }

    #[allow(dead_code)]
    pub fn set_status(&mut self, message: impl Into<String>) {
        self.status_message = Some(message.into());
    }

    #[allow(dead_code)]
    pub fn clear_status(&mut self) {
        self.status_message = None;
    }

    pub fn queue_command(&mut self, command: AppCommand) {
        self.pending_commands.push(command);
    }

    pub fn take_commands(&mut self) -> Vec<AppCommand> {
        std::mem::take(&mut self.pending_commands)
    }

    pub fn take_action(&mut self) -> Option<AppAction> {
        self.pending_action.take()
    }

    pub fn apply_event(&mut self, event: BackendEvent) {
        match event {
            BackendEvent::SandboxesLoaded(result) => {
                self.sandboxes_loading = false;
                match result {
                    Ok(items) => {
                        let previous = self.selected_sandbox_id();
                        self.sandboxes = items;
                        self.sandboxes_selected = select_preserving_id(&self.sandboxes, previous);
                        self.status_message = Some("Sandboxes updated".to_string());
                    }
                    Err(err) => {
                        self.status_message = Some(err);
                    }
                }
            }
            BackendEvent::VolumesLoaded(result) => {
                self.volumes_loading = false;
                match result {
                    Ok(items) => {
                        let previous = self.selected_volume_id();
                        self.volumes = items;
                        self.volumes_selected = select_preserving_id(&self.volumes, previous);
                        self.status_message = Some("Volumes updated".to_string());
                    }
                    Err(err) => {
                        self.status_message = Some(err);
                    }
                }
            }
            BackendEvent::VolumeDeleted(result) => match result {
                Ok(name) => {
                    self.status_message = Some(format!("Deleted volume '{}'", name));
                    self.volumes_loading = true;
                    self.queue_command(AppCommand::RefreshVolumes);
                }
                Err(err) => {
                    self.status_message = Some(err);
                }
            },
            BackendEvent::VolumeDownloaded(result) => match result {
                Ok(dest) => {
                    self.status_message = Some(format!("Downloaded to '{}'", dest));
                }
                Err(err) => {
                    self.status_message = Some(err);
                }
            },
        }
    }

    fn handle_sandboxes_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('r') => {
                self.sandboxes_loading = true;
                self.queue_command(AppCommand::RefreshSandboxes);
            }
            KeyCode::Down | KeyCode::Char('j') => self.select_next_sandbox(),
            KeyCode::Up | KeyCode::Char('k') => self.select_prev_sandbox(),
            KeyCode::Enter | KeyCode::Char('e') => {
                if let Some(id) = self.selected_sandbox_id() {
                    self.pending_action = Some(AppAction::EnterSandbox { id });
                    self.running = false;
                }
            }
            _ => {}
        }
    }

    fn handle_volumes_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('r') => {
                self.volumes_loading = true;
                self.queue_command(AppCommand::RefreshVolumes);
            }
            KeyCode::Down | KeyCode::Char('j') => self.select_next_volume(),
            KeyCode::Up | KeyCode::Char('k') => self.select_prev_volume(),
            KeyCode::Char('x') => {
                if let Some(name) = self.selected_volume_name() {
                    self.input = Some(InputMode::Confirm {
                        prompt: format!("Delete volume '{}'? (y/n)", name),
                        kind: ConfirmKind::DeleteVolume { name },
                    });
                } else if let Some(display) = self.selected_volume_display_name() {
                    self.status_message = Some(format!(
                        "Volume '{}' has no name; delete requires a named volume.",
                        display
                    ));
                }
            }
            KeyCode::Char('g') => {
                if let Some(name) = self.selected_volume_name() {
                    self.input = Some(InputMode::Text {
                        prompt: format!(
                            "Download from '{}': <remote_path> [local_destination]",
                            name
                        ),
                        buffer: String::new(),
                        kind: TextKind::DownloadVolume { name },
                    });
                } else if let Some(display) = self.selected_volume_display_name() {
                    self.status_message = Some(format!(
                        "Volume '{}' has no name; download requires a named volume.",
                        display
                    ));
                }
            }
            _ => {}
        }
    }

    fn handle_input(&mut self, key: KeyEvent) -> bool {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('c') | KeyCode::Char('q') => {
                    self.running = false;
                    self.input = None;
                    return true;
                }
                _ => {}
            }
        }

        let Some(mode) = self.input.clone() else {
            return false;
        };

        match mode {
            InputMode::Confirm { prompt: _, kind } => {
                match key.code {
                    KeyCode::Char('y') | KeyCode::Char('Y') => {
                        self.input = None;
                        match kind {
                            ConfirmKind::DeleteVolume { name } => {
                                self.queue_command(AppCommand::DeleteVolume { name });
                            }
                        }
                    }
                    KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                        self.input = None;
                    }
                    _ => {}
                }
                true
            }
            InputMode::Text {
                prompt: _,
                mut buffer,
                kind,
            } => {
                match key.code {
                    KeyCode::Esc => {
                        self.input = None;
                    }
                    KeyCode::Enter => {
                        let trimmed = buffer.trim().to_string();
                        self.input = None;
                        if trimmed.is_empty() {
                            self.status_message = Some("Provide a remote path".to_string());
                            return true;
                        }
                        let mut parts = trimmed.split_whitespace();
                        let remote = parts.next().map(str::to_string);
                        let local = parts.next().map(str::to_string);
                        if parts.next().is_some() || remote.is_none() {
                            self.status_message =
                                Some("Use: <remote_path> [local_destination]".to_string());
                            return true;
                        }
                        match kind {
                            TextKind::DownloadVolume { name } => {
                                self.queue_command(AppCommand::DownloadVolume {
                                    name,
                                    remote_path: remote.unwrap(),
                                    local_destination: local,
                                });
                            }
                        }
                    }
                    KeyCode::Backspace => {
                        buffer.pop();
                        self.input = Some(InputMode::Text {
                            prompt: match kind {
                                TextKind::DownloadVolume { ref name } => format!(
                                    "Download from '{}': <remote_path> [local_destination]",
                                    name
                                ),
                            },
                            buffer,
                            kind,
                        });
                    }
                    KeyCode::Char(c) => {
                        buffer.push(c);
                        self.input = Some(InputMode::Text {
                            prompt: match kind {
                                TextKind::DownloadVolume { ref name } => format!(
                                    "Download from '{}': <remote_path> [local_destination]",
                                    name
                                ),
                            },
                            buffer,
                            kind,
                        });
                    }
                    _ => {}
                }
                true
            }
        }
    }

    fn selected_sandbox_id(&self) -> Option<String> {
        self.sandboxes_selected
            .and_then(|idx| self.sandboxes.get(idx))
            .map(|row| row.id.clone())
    }

    fn selected_volume_id(&self) -> Option<String> {
        self.volumes_selected
            .and_then(|idx| self.volumes.get(idx))
            .map(|row| row.id.clone())
    }

    fn selected_volume_name(&self) -> Option<String> {
        self.volumes_selected
            .and_then(|idx| self.volumes.get(idx))
            .and_then(|row| row.canonical_name.clone())
    }

    fn selected_volume_display_name(&self) -> Option<String> {
        self.volumes_selected
            .and_then(|idx| self.volumes.get(idx))
            .map(|row| row.name.clone())
    }

    fn select_next_sandbox(&mut self) {
        self.sandboxes_selected = select_next(self.sandboxes_selected, self.sandboxes.len());
    }

    fn select_prev_sandbox(&mut self) {
        self.sandboxes_selected = select_prev(self.sandboxes_selected, self.sandboxes.len());
    }

    fn select_next_volume(&mut self) {
        self.volumes_selected = select_next(self.volumes_selected, self.volumes.len());
    }

    fn select_prev_volume(&mut self) {
        self.volumes_selected = select_prev(self.volumes_selected, self.volumes.len());
    }
}

fn select_next(current: Option<usize>, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let next = match current {
        Some(idx) => {
            if idx + 1 >= len {
                0
            } else {
                idx + 1
            }
        }
        None => 0,
    };
    Some(next)
}

fn select_prev(current: Option<usize>, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let prev = match current {
        Some(idx) => {
            if idx == 0 {
                len - 1
            } else {
                idx - 1
            }
        }
        None => 0,
    };
    Some(prev)
}

fn select_preserving_id<T: Identifiable>(items: &[T], previous: Option<String>) -> Option<usize> {
    if items.is_empty() {
        return None;
    }
    if let Some(prev) = previous
        && let Some(idx) = items.iter().position(|item| item.id() == prev)
    {
        return Some(idx);
    }
    Some(0)
}

trait Identifiable {
    fn id(&self) -> &str;
}

impl Identifiable for SandboxRow {
    fn id(&self) -> &str {
        &self.id
    }
}

impl Identifiable for VolumeRow {
    fn id(&self) -> &str {
        &self.id
    }
}
