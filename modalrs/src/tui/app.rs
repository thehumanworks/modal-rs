//! Application state for the modalrs TUI.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use path_slash::{PathBufExt, PathExt};
use std::path::{Path, PathBuf};

pub const VOLUME_PREVIEW_LIMIT: usize = 256 * 1024;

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

#[derive(Debug, Clone)]
pub struct TunnelRow {
    pub container_port: u32,
    pub host: String,
    pub port: u32,
    pub unencrypted_host: Option<String>,
    pub unencrypted_port: Option<u32>,
}

impl TunnelRow {
    pub fn url(&self) -> String {
        if let (Some(host), Some(port)) = (&self.unencrypted_host, self.unencrypted_port) {
            format!("http://{}:{}", host, port)
        } else {
            format!("https://{}", self.host)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeEntryKind {
    File,
    Directory,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeEntryRow {
    pub path: PathBuf,
    pub path_slash: String,
    pub name: String,
    pub entry_type: VolumeEntryKind,
    pub size: u64,
    pub mtime: u64,
}

impl VolumeEntryRow {
    pub fn is_dir(&self) -> bool {
        matches!(self.entry_type, VolumeEntryKind::Directory)
    }
}

#[derive(Debug, Clone)]
pub enum VolumeFileContent {
    Loading,
    Empty,
    Text { content: String, truncated: bool },
    Binary,
    TooLarge { size: u64, limit: usize },
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyOutcome {
    Copied,
    Binary,
    TooLarge,
}

#[derive(Debug, Clone)]
pub struct VolumeFileView {
    pub path: String,
    pub content: VolumeFileContent,
    pub scroll: u16,
    pub line_count: usize,
}

impl VolumeFileView {
    fn loading(path: String) -> Self {
        Self {
            path,
            content: VolumeFileContent::Loading,
            scroll: 0,
            line_count: 1,
        }
    }

    fn with_content(path: String, content: VolumeFileContent, line_count: usize) -> Self {
        Self {
            path,
            content,
            scroll: 0,
            line_count: line_count.max(1),
        }
    }

    fn max_scroll(&self, viewport_height: u16) -> u16 {
        let viewport = viewport_height.max(1) as usize;
        let max = self.line_count.saturating_sub(viewport);
        max.min(u16::MAX as usize) as u16
    }
}

#[derive(Debug, Clone)]
pub struct VolumeBrowserState {
    pub volume_id: String,
    pub volume_name: String,
    pub path_stack: Vec<PathBuf>,
    pub entries: Vec<VolumeEntryRow>,
    pub selected: Option<usize>,
    pub loading: bool,
    pub viewer: Option<VolumeFileView>,
}

impl VolumeBrowserState {
    fn new(volume_id: String, volume_name: String) -> Self {
        Self {
            volume_id,
            volume_name,
            path_stack: vec![PathBuf::from_slash("/")],
            entries: Vec::new(),
            selected: None,
            loading: true,
            viewer: None,
        }
    }

    pub fn current_path(&self) -> &Path {
        self.path_stack
            .last()
            .map(PathBuf::as_path)
            .unwrap_or_else(|| Path::new("/"))
    }

    pub fn current_path_slash(&self) -> String {
        self.current_path().to_slash_lossy().into_owned()
    }

    fn selected_entry(&self) -> Option<&VolumeEntryRow> {
        self.selected.and_then(|idx| self.entries.get(idx))
    }

    fn selected_entry_path(&self) -> Option<String> {
        self.selected_entry().map(|entry| entry.path_slash.clone())
    }
}

#[derive(Debug)]
pub enum BackendEvent {
    SandboxesLoaded(Result<Vec<SandboxRow>, String>),
    SandboxTerminated(Result<String, String>),
    VolumesLoaded(Result<Vec<VolumeRow>, String>),
    VolumeDeleted(Result<String, String>),
    VolumeDownloaded(Result<String, String>),
    VolumeFilesListed {
        volume_id: String,
        path: String,
        result: Result<Vec<VolumeEntryRow>, String>,
    },
    VolumeFileLoaded {
        volume_id: String,
        path: String,
        result: Result<Vec<u8>, String>,
    },
    VolumeFileCopied(Result<CopyOutcome, String>),
    VolumeFileDownloaded(Result<String, String>),
    VolumeDirectoryDownloaded(Result<String, String>),
    TunnelsLoaded(Result<Vec<TunnelRow>, String>),
    AllSandboxesTerminated(Result<(), String>),
    AllVolumesDeleted(Result<(), String>),
    TextCopied(Result<(), String>),
}

#[derive(Debug)]
pub enum AppCommand {
    RefreshSandboxes,
    RefreshVolumes,
    TerminateSandbox {
        id: String,
        name: String,
    },
    DeleteVolume {
        name: String,
    },
    DownloadVolume {
        name: String,
        remote_path: String,
        local_destination: Option<String>,
    },
    ListVolumeFiles {
        volume_id: String,
        path: String,
    },
    FetchVolumeFile {
        volume_id: String,
        path: String,
    },
    CopyVolumeFile {
        volume_id: String,
        path: String,
    },
    DownloadVolumeFile {
        volume_id: String,
        path: String,
        local_destination: Option<String>,
    },
    DownloadVolumeDirectory {
        volume_id: String,
        path: String,
        local_destination: Option<String>,
    },
    RefreshTunnels {
        sandbox_id: String,
    },
    CopyText {
        text: String,
    },
    TerminateAllSandboxes,
    DeleteAllVolumes,
}

#[derive(Debug)]
pub enum AppAction {
    EnterSandbox { id: String },
}

#[derive(Debug, Clone)]
pub enum ConfirmKind {
    DeleteVolume { name: String },
    TerminateSandbox { id: String, name: String },
    TerminateAllSandboxes,
    DeleteAllVolumes,
}

#[derive(Debug, Clone)]
pub enum TextKind {
    DownloadVolume {
        name: String,
    },
    DownloadVolumeEntry {
        volume_id: String,
        path: String,
        entry_type: VolumeEntryKind,
    },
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
    Tunnels,
}

impl Screen {
    pub fn title(&self) -> &'static str {
        match self {
            Screen::Dashboard => "Dashboard",
            Screen::Sandboxes => "Sandboxes",
            Screen::Volumes => "Volumes",
            Screen::Logs => "Logs",
            Screen::Help => "Help",
            Screen::Tunnels => "Tunnels",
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
    pub volume_browser: Option<VolumeBrowserState>,
    pub tunnels: Vec<TunnelRow>,
    pub tunnels_loading: bool,
    pub tunnels_selected: Option<usize>,
    pub current_sandbox_id: Option<String>,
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
            volume_browser: None,
            tunnels: Vec::new(),
            tunnels_loading: false,
            tunnels_selected: None,
            current_sandbox_id: None,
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

        if key.code == KeyCode::Esc
            && self.screen == Screen::Volumes
            && self.volume_browser.is_some()
        {
            self.handle_volumes_key(key);
            return;
        }
        if key.code == KeyCode::Esc && self.screen == Screen::Tunnels {
            self.handle_tunnels_key(key);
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
            KeyCode::Char('1') => {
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
                Screen::Tunnels => self.handle_tunnels_key(key),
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
            BackendEvent::SandboxTerminated(result) => match result {
                Ok(name) => {
                    self.status_message = Some(format!("Terminated sandbox '{}'", name));
                    self.sandboxes_loading = true;
                    self.queue_command(AppCommand::RefreshSandboxes);
                }
                Err(err) => {
                    self.status_message = Some(err);
                }
            },
            BackendEvent::AllSandboxesTerminated(result) => match result {
                Ok(()) => {
                    self.status_message = Some("Terminated all sandboxes".to_string());
                    self.sandboxes_loading = true;
                    self.queue_command(AppCommand::RefreshSandboxes);
                }
                Err(err) => {
                    self.status_message = Some(err);
                }
            },
            BackendEvent::AllVolumesDeleted(result) => match result {
                Ok(()) => {
                    self.status_message = Some("Deleted all volumes".to_string());
                    self.volumes_loading = true;
                    self.queue_command(AppCommand::RefreshVolumes);
                }
                Err(err) => {
                    self.status_message = Some(err);
                }
            },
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
            BackendEvent::TunnelsLoaded(result) => {
                self.tunnels_loading = false;
                match result {
                    Ok(items) => {
                        self.tunnels = items;
                        // Preserve selection logic could be added here if needed,
                        // for now just reset to first item if selection is invalid
                        if !self.tunnels.is_empty() {
                            if self.tunnels_selected.is_none() {
                                self.tunnels_selected = Some(0);
                            }
                        } else {
                            self.tunnels_selected = None;
                        }
                        self.status_message = Some("Tunnels updated".to_string());
                    }
                    Err(err) => {
                        self.status_message = Some(err);
                    }
                }
            }
            BackendEvent::TextCopied(result) => match result {
                Ok(()) => {
                    self.status_message = Some("Copied to clipboard".to_string());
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
            BackendEvent::VolumeFilesListed {
                volume_id,
                path,
                result,
            } => {
                let Some(browser) = self.volume_browser.as_mut() else {
                    return;
                };

                if browser.volume_id != volume_id || browser.current_path_slash() != path {
                    return;
                }

                browser.loading = false;
                match result {
                    Ok(mut entries) => {
                        let previous = browser.selected_entry_path();
                        sort_volume_entries(&mut entries);
                        browser.entries = entries;
                        browser.selected = select_preserving_id(&browser.entries, previous);
                        if browser.entries.is_empty() {
                            browser.selected = None;
                        }
                    }
                    Err(err) => {
                        self.status_message = Some(err);
                    }
                }
            }
            BackendEvent::VolumeFileLoaded {
                volume_id,
                path,
                result,
            } => {
                let Some(browser) = self.volume_browser.as_mut() else {
                    return;
                };

                if browser.volume_id != volume_id {
                    return;
                }

                let Some(viewer) = browser.viewer.as_mut() else {
                    return;
                };

                if viewer.path != path {
                    return;
                }

                let (content, line_count) = match result {
                    Ok(bytes) => decode_volume_bytes(bytes),
                    Err(err) => (VolumeFileContent::Error(err), 1),
                };

                viewer.content = content;
                viewer.line_count = line_count.max(1);
                viewer.scroll = 0;
            }
            BackendEvent::VolumeFileCopied(result) => match result {
                Ok(CopyOutcome::Copied) => {
                    self.status_message = Some("Copied to clipboard".to_string());
                }
                Ok(CopyOutcome::Binary) => {
                    self.status_message = Some("Binary content not copied".to_string());
                }
                Ok(CopyOutcome::TooLarge) => {
                    self.status_message = Some("File too large to copy".to_string());
                }
                Err(err) => {
                    self.status_message = Some(err);
                }
            },
            BackendEvent::VolumeFileDownloaded(result)
            | BackendEvent::VolumeDirectoryDownloaded(result) => match result {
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
            KeyCode::Char('t') => {
                if let Some(id) = self.selected_sandbox_id() {
                    self.current_sandbox_id = Some(id.clone());
                    self.screen = Screen::Tunnels;
                    self.tunnels_loading = true;
                    self.tunnels.clear();
                    self.tunnels_selected = None;
                    self.queue_command(AppCommand::RefreshTunnels { sandbox_id: id });
                }
            }
            KeyCode::Char('x') => {
                if let (Some(id), Some(name)) =
                    (self.selected_sandbox_id(), self.selected_sandbox_name())
                {
                    self.input = Some(InputMode::Confirm {
                        prompt: format!("Terminate sandbox '{}'? (y/n)", name),
                        kind: ConfirmKind::TerminateSandbox { id, name },
                    });
                }
            }
            KeyCode::Char('X') => {
                if !self.sandboxes.is_empty() {
                    self.input = Some(InputMode::Confirm {
                        prompt: "Terminate ALL sandboxes? (y/n)".to_string(),
                        kind: ConfirmKind::TerminateAllSandboxes,
                    });
                }
            }
            _ => {}
        }
    }

    fn handle_tunnels_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Backspace | KeyCode::Left => {
                self.screen = Screen::Sandboxes;
                self.current_sandbox_id = None;
            }
            KeyCode::Char('r') => {
                if let Some(id) = self.current_sandbox_id.clone() {
                    self.tunnels_loading = true;
                    self.queue_command(AppCommand::RefreshTunnels { sandbox_id: id });
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.tunnels_selected = select_next(self.tunnels_selected, self.tunnels.len());
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.tunnels_selected = select_prev(self.tunnels_selected, self.tunnels.len());
            }
            KeyCode::Char('c') => {
                if let Some(tunnel) = self.selected_tunnel() {
                    self.queue_command(AppCommand::CopyText { text: tunnel.url() });
                }
            }
            _ => {}
        }
    }

    fn handle_volumes_key(&mut self, key: KeyEvent) {
        if self.volume_browser.is_some() {
            self.handle_volume_browser_key(key);
            return;
        }

        match key.code {
            KeyCode::Char('r') => {
                self.volumes_loading = true;
                self.queue_command(AppCommand::RefreshVolumes);
            }
            KeyCode::Down | KeyCode::Char('j') => self.select_next_volume(),
            KeyCode::Up | KeyCode::Char('k') => self.select_prev_volume(),
            KeyCode::Enter => {
                if let (Some(id), Some(name)) = (
                    self.selected_volume_id(),
                    self.selected_volume_display_name(),
                ) {
                    let browser = VolumeBrowserState::new(id.clone(), name);
                    self.volume_browser = Some(browser);
                    self.queue_command(AppCommand::ListVolumeFiles {
                        volume_id: id,
                        path: "/".to_string(),
                    });
                }
            }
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
            KeyCode::Char('X') => {
                if !self.volumes.is_empty() {
                    self.input = Some(InputMode::Confirm {
                        prompt: "Delete ALL volumes? (y/n)".to_string(),
                        kind: ConfirmKind::DeleteAllVolumes,
                    });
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

    fn handle_volume_browser_key(&mut self, key: KeyEvent) {
        if key.code == KeyCode::Esc {
            self.volume_browser = None;
            return;
        }

        if self
            .volume_browser
            .as_ref()
            .and_then(|browser| browser.viewer.as_ref())
            .is_some()
        {
            self.handle_volume_viewer_key(key);
            return;
        }

        let mut command = None;
        let mut open_entry = None;
        let mut next_input = None;
        let mut status_message = None;

        {
            let Some(browser) = self.volume_browser.as_mut() else {
                return;
            };
            match key.code {
                KeyCode::Left | KeyCode::Backspace => {
                    if browser.path_stack.len() > 1 {
                        browser.path_stack.pop();
                        let path = browser.current_path_slash();
                        let volume_id = browser.volume_id.clone();
                        browser.loading = true;
                        browser.viewer = None;
                        browser.entries.clear();
                        browser.selected = None;
                        command = Some(AppCommand::ListVolumeFiles { volume_id, path });
                    }
                }
                KeyCode::Char('r') => {
                    let path = browser.current_path_slash();
                    let volume_id = browser.volume_id.clone();
                    browser.loading = true;
                    command = Some(AppCommand::ListVolumeFiles { volume_id, path });
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    browser.selected = select_next(browser.selected, browser.entries.len());
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    browser.selected = select_prev(browser.selected, browser.entries.len());
                }
                KeyCode::Char('c') => {
                    if let Some(entry) = browser.selected_entry().cloned() {
                        if entry.is_dir() {
                            // No-op for directories.
                        } else if entry.size > VOLUME_PREVIEW_LIMIT as u64 {
                            status_message = Some("File too large to copy".to_string());
                        } else {
                            let volume_id = browser.volume_id.clone();
                            command = Some(AppCommand::CopyVolumeFile {
                                volume_id,
                                path: entry.path_slash,
                            });
                        }
                    }
                }
                KeyCode::Char('d') => {
                    if let Some(entry) = browser.selected_entry().cloned() {
                        let entry_type = entry.entry_type;
                        let kind = TextKind::DownloadVolumeEntry {
                            volume_id: browser.volume_id.clone(),
                            path: entry.path_slash,
                            entry_type,
                        };
                        next_input = Some(InputMode::Text {
                            prompt: text_prompt(&kind),
                            buffer: String::new(),
                            kind,
                        });
                    }
                }
                KeyCode::Enter => {
                    let Some(entry) = browser.selected_entry().cloned() else {
                        return;
                    };

                    if entry.is_dir() {
                        let next_path = entry.path.clone();
                        let next_path_slash = entry.path_slash.clone();
                        let volume_id = browser.volume_id.clone();
                        browser.path_stack.push(next_path.clone());
                        browser.loading = true;
                        browser.viewer = None;
                        browser.entries.clear();
                        browser.selected = None;
                        command = Some(AppCommand::ListVolumeFiles {
                            volume_id,
                            path: next_path_slash,
                        });
                    } else {
                        open_entry = Some(entry);
                    }
                }
                _ => {}
            }
        }

        if let Some(input) = next_input {
            self.input = Some(input);
        }

        if let Some(message) = status_message {
            self.status_message = Some(message);
        }

        if let Some(entry) = open_entry {
            command = self.open_volume_file(entry);
        }

        if let Some(command) = command {
            self.queue_command(command);
        }
    }

    fn handle_volume_viewer_key(&mut self, key: KeyEvent) {
        if key.code == KeyCode::Esc {
            self.volume_browser = None;
            return;
        }

        let viewport_height = self.volume_viewport_height();
        let mut command = None;
        let mut next_input = None;
        let mut status_message = None;

        {
            let Some(browser) = self.volume_browser.as_mut() else {
                return;
            };
            let Some(viewer) = browser.viewer.as_mut() else {
                return;
            };

            match key.code {
                KeyCode::Left | KeyCode::Backspace => {
                    browser.viewer = None;
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    let max_scroll = viewer.max_scroll(viewport_height);
                    viewer.scroll = viewer.scroll.saturating_add(1).min(max_scroll);
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    viewer.scroll = viewer.scroll.saturating_sub(1);
                }
                KeyCode::Char('c') => match viewer.content {
                    VolumeFileContent::TooLarge { .. } => {
                        status_message = Some("File too large to copy".to_string());
                    }
                    VolumeFileContent::Binary => {
                        status_message = Some("Binary content not copied".to_string());
                    }
                    _ => {
                        command = Some(AppCommand::CopyVolumeFile {
                            volume_id: browser.volume_id.clone(),
                            path: viewer.path.clone(),
                        });
                    }
                },
                KeyCode::Char('d') => {
                    let kind = TextKind::DownloadVolumeEntry {
                        volume_id: browser.volume_id.clone(),
                        path: viewer.path.clone(),
                        entry_type: VolumeEntryKind::File,
                    };
                    next_input = Some(InputMode::Text {
                        prompt: text_prompt(&kind),
                        buffer: String::new(),
                        kind,
                    });
                }
                _ => {}
            }
        }

        if let Some(input) = next_input {
            self.input = Some(input);
        }

        if let Some(message) = status_message {
            self.status_message = Some(message);
        }

        if let Some(command) = command {
            self.queue_command(command);
        }
    }

    fn open_volume_file(&mut self, entry: VolumeEntryRow) -> Option<AppCommand> {
        let browser = self.volume_browser.as_mut()?;

        let volume_id = browser.volume_id.clone();
        let path = entry.path_slash.clone();
        if entry.size > VOLUME_PREVIEW_LIMIT as u64 {
            browser.viewer = Some(VolumeFileView::with_content(
                path,
                VolumeFileContent::TooLarge {
                    size: entry.size,
                    limit: VOLUME_PREVIEW_LIMIT,
                },
                1,
            ));
            return None;
        }

        if entry.size == 0 {
            browser.viewer = Some(VolumeFileView::with_content(
                path,
                VolumeFileContent::Empty,
                1,
            ));
            return None;
        }

        browser.viewer = Some(VolumeFileView::loading(path.clone()));
        Some(AppCommand::FetchVolumeFile { volume_id, path })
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
                            ConfirmKind::TerminateSandbox { id, name } => {
                                self.queue_command(AppCommand::TerminateSandbox { id, name });
                            }
                            ConfirmKind::TerminateAllSandboxes => {
                                self.queue_command(AppCommand::TerminateAllSandboxes);
                            }
                            ConfirmKind::DeleteAllVolumes => {
                                self.queue_command(AppCommand::DeleteAllVolumes);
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
                        match kind {
                            TextKind::DownloadVolume { name } => {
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
                                self.queue_command(AppCommand::DownloadVolume {
                                    name,
                                    remote_path: remote.unwrap(),
                                    local_destination: local,
                                });
                            }
                            TextKind::DownloadVolumeEntry {
                                volume_id,
                                path,
                                entry_type,
                            } => {
                                let destination = if trimmed.is_empty() {
                                    None
                                } else {
                                    Some(trimmed)
                                };
                                if matches!(entry_type, VolumeEntryKind::Directory) {
                                    self.queue_command(AppCommand::DownloadVolumeDirectory {
                                        volume_id,
                                        path,
                                        local_destination: destination,
                                    });
                                } else {
                                    self.queue_command(AppCommand::DownloadVolumeFile {
                                        volume_id,
                                        path,
                                        local_destination: destination,
                                    });
                                }
                            }
                        }
                    }
                    KeyCode::Backspace => {
                        buffer.pop();
                        self.input = Some(InputMode::Text {
                            prompt: text_prompt(&kind),
                            buffer,
                            kind,
                        });
                    }
                    KeyCode::Char(c) => {
                        buffer.push(c);
                        self.input = Some(InputMode::Text {
                            prompt: text_prompt(&kind),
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

    fn selected_sandbox_name(&self) -> Option<String> {
        self.sandboxes_selected
            .and_then(|idx| self.sandboxes.get(idx))
            .map(|row| row.name.clone())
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

    fn selected_tunnel(&self) -> Option<&TunnelRow> {
        self.tunnels_selected.and_then(|idx| self.tunnels.get(idx))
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

    fn volume_viewport_height(&self) -> u16 {
        self.terminal_height
            .saturating_sub(4)
            .saturating_sub(2)
            .max(1)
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

fn sort_volume_entries(entries: &mut [VolumeEntryRow]) {
    entries.sort_by(|a, b| {
        let a_dir = a.is_dir();
        let b_dir = b.is_dir();
        match (a_dir, b_dir) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.name.cmp(&b.name),
        }
    });
}

fn decode_volume_bytes(bytes: Vec<u8>) -> (VolumeFileContent, usize) {
    if bytes.is_empty() {
        return (VolumeFileContent::Empty, 1);
    }

    let mut truncated = false;
    let bytes = if bytes.len() > VOLUME_PREVIEW_LIMIT {
        truncated = true;
        bytes[..VOLUME_PREVIEW_LIMIT].to_vec()
    } else {
        bytes
    };

    match String::from_utf8(bytes) {
        Ok(text) => {
            let lines = count_lines(&text);
            (
                VolumeFileContent::Text {
                    content: text,
                    truncated,
                },
                lines,
            )
        }
        Err(_) => (VolumeFileContent::Binary, 1),
    }
}

fn text_prompt(kind: &TextKind) -> String {
    match kind {
        TextKind::DownloadVolume { name } => {
            format!(
                "Download from '{}': <remote_path> [local_destination]",
                name
            )
        }
        TextKind::DownloadVolumeEntry { entry_type, .. } => {
            if matches!(entry_type, VolumeEntryKind::Directory) {
                "Download directory to: <path>".to_string()
            } else {
                "Download file to: <path>".to_string()
            }
        }
    }
}

fn count_lines(text: &str) -> usize {
    if text.is_empty() {
        return 1;
    }

    let mut count = text.lines().count();
    if text.ends_with('\n') {
        count += 1;
    }
    count.max(1)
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

impl Identifiable for VolumeEntryRow {
    fn id(&self) -> &str {
        &self.path_slash
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use path_slash::PathBufExt;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn sandbox_row(id: &str) -> SandboxRow {
        SandboxRow {
            id: id.to_string(),
            name: id.to_string(),
        }
    }

    fn tunnel_row(port: u32) -> TunnelRow {
        TunnelRow {
            container_port: port,
            host: "example.com".to_string(),
            port: 443,
            unencrypted_host: None,
            unencrypted_port: None,
        }
    }

    fn volume_row(id: &str) -> VolumeRow {
        VolumeRow {
            id: id.to_string(),
            name: id.to_string(),
            canonical_name: Some(id.to_string()),
        }
    }

    fn entry(path: &str, name: &str, entry_type: VolumeEntryKind) -> VolumeEntryRow {
        VolumeEntryRow {
            path: PathBuf::from_slash(path),
            path_slash: path.to_string(),
            name: name.to_string(),
            entry_type,
            size: 0,
            mtime: 0,
        }
    }

    #[test]
    fn t_on_sandbox_opens_tunnels() {
        let mut app = App::default();
        app.screen = Screen::Sandboxes;
        app.sandboxes = vec![sandbox_row("sb-1")];
        app.sandboxes_selected = Some(0);

        app.handle_key(key(KeyCode::Char('t')));

        assert_eq!(app.screen, Screen::Tunnels);
        assert_eq!(app.current_sandbox_id.as_deref(), Some("sb-1"));
        assert!(app.tunnels_loading);

        let commands = app.take_commands();
        assert_eq!(commands.len(), 1);
        match &commands[0] {
            AppCommand::RefreshTunnels { sandbox_id } => {
                assert_eq!(sandbox_id, "sb-1");
            }
            other => panic!("unexpected command: {:?}", other),
        }
    }

    #[test]
    fn x_on_sandbox_prompts_confirmation() {
        let mut app = App::default();
        app.screen = Screen::Sandboxes;
        app.sandboxes = vec![sandbox_row("sb-1")];
        app.sandboxes_selected = Some(0);

        app.handle_key(key(KeyCode::Char('x')));

        match app.input.clone() {
            Some(InputMode::Confirm { prompt, kind }) => {
                assert_eq!(prompt, "Terminate sandbox 'sb-1'? (y/n)");
                match kind {
                    ConfirmKind::TerminateSandbox { id, name } => {
                        assert_eq!(id, "sb-1");
                        assert_eq!(name, "sb-1");
                    }
                    other => panic!("unexpected confirm kind: {:?}", other),
                }
            }
            other => panic!("expected confirm input, got {:?}", other),
        }
    }

    #[test]
    fn confirm_terminate_sandbox_queues_command() {
        let mut app = App::default();
        app.input = Some(InputMode::Confirm {
            prompt: "Terminate sandbox 'sb-1'? (y/n)".to_string(),
            kind: ConfirmKind::TerminateSandbox {
                id: "sb-1".to_string(),
                name: "sb-1".to_string(),
            },
        });

        app.handle_key(key(KeyCode::Char('y')));

        assert!(app.input.is_none());
        let commands = app.take_commands();
        assert_eq!(commands.len(), 1);
        match &commands[0] {
            AppCommand::TerminateSandbox { id, name } => {
                assert_eq!(id, "sb-1");
                assert_eq!(name, "sb-1");
            }
            other => panic!("unexpected command: {:?}", other),
        }
    }

    #[test]
    fn esc_on_tunnels_returns_to_sandboxes() {
        let mut app = App::default();
        app.screen = Screen::Tunnels;
        app.current_sandbox_id = Some("sb-1".to_string());

        app.handle_key(key(KeyCode::Esc));

        assert_eq!(app.screen, Screen::Sandboxes);
        assert_eq!(app.current_sandbox_id, None);
    }

    #[test]
    fn copy_on_tunnel_queues_copy_command() {
        let mut app = App::default();
        app.screen = Screen::Tunnels;
        app.tunnels = vec![tunnel_row(8080)];
        app.tunnels_selected = Some(0);

        app.handle_key(key(KeyCode::Char('c')));

        let commands = app.take_commands();
        assert_eq!(commands.len(), 1);
        match &commands[0] {
            AppCommand::CopyText { text } => {
                assert_eq!(text, "https://example.com");
            }
            other => panic!("unexpected command: {:?}", other),
        }
    }

    #[test]
    fn enter_volume_opens_browser_at_root() {
        let mut app = App::default();
        app.screen = Screen::Volumes;
        app.volumes = vec![volume_row("vol-1")];
        app.volumes_selected = Some(0);

        app.handle_key(key(KeyCode::Enter));

        let browser = app.volume_browser.as_ref().expect("browser");
        assert_eq!(browser.volume_id, "vol-1");
        assert_eq!(browser.current_path_slash(), "/");
        assert!(browser.loading);

        let commands = app.take_commands();
        assert_eq!(commands.len(), 1);
        match &commands[0] {
            AppCommand::ListVolumeFiles { volume_id, path } => {
                assert_eq!(volume_id, "vol-1");
                assert_eq!(path, "/");
            }
            other => panic!("unexpected command: {:?}", other),
        }
    }

    #[test]
    fn enter_directory_pushes_path_and_lists() {
        let mut app = App::default();
        app.screen = Screen::Volumes;
        let mut browser = VolumeBrowserState::new("vol-1".to_string(), "vol-1".to_string());
        browser.loading = false;
        browser.entries = vec![entry("/data", "data", VolumeEntryKind::Directory)];
        browser.selected = Some(0);
        app.volume_browser = Some(browser);

        app.handle_key(key(KeyCode::Enter));

        let browser = app.volume_browser.as_ref().expect("browser");
        assert_eq!(browser.current_path_slash(), "/data");
        let commands = app.take_commands();
        assert_eq!(commands.len(), 1);
        match &commands[0] {
            AppCommand::ListVolumeFiles { volume_id, path } => {
                assert_eq!(volume_id, "vol-1");
                assert_eq!(path, "/data");
            }
            other => panic!("unexpected command: {:?}", other),
        }
    }

    #[test]
    fn backspace_pops_path() {
        let mut app = App::default();
        app.screen = Screen::Volumes;
        let mut browser = VolumeBrowserState::new("vol-1".to_string(), "vol-1".to_string());
        browser.path_stack.push(PathBuf::from_slash("/data"));
        browser.loading = false;
        app.volume_browser = Some(browser);

        app.handle_key(key(KeyCode::Backspace));

        let browser = app.volume_browser.as_ref().expect("browser");
        assert_eq!(browser.current_path_slash(), "/");
        let commands = app.take_commands();
        assert_eq!(commands.len(), 1);
        match &commands[0] {
            AppCommand::ListVolumeFiles { volume_id, path } => {
                assert_eq!(volume_id, "vol-1");
                assert_eq!(path, "/");
            }
            other => panic!("unexpected command: {:?}", other),
        }
    }

    #[test]
    fn esc_returns_to_volume_list() {
        let mut app = App::default();
        app.screen = Screen::Volumes;
        app.volume_browser = Some(VolumeBrowserState::new(
            "vol-1".to_string(),
            "vol-1".to_string(),
        ));

        app.handle_key(key(KeyCode::Esc));

        assert!(app.volume_browser.is_none());
        assert!(app.running);
    }

    #[test]
    fn selection_preserved_on_refresh() {
        let mut app = App::default();
        app.screen = Screen::Volumes;
        let mut browser = VolumeBrowserState::new("vol-1".to_string(), "vol-1".to_string());
        browser.loading = false;
        browser.entries = vec![
            entry("/b", "b", VolumeEntryKind::File),
            entry("/a", "a", VolumeEntryKind::File),
        ];
        browser.selected = Some(0);
        app.volume_browser = Some(browser);

        let refreshed = vec![
            entry("/c", "c", VolumeEntryKind::File),
            entry("/b", "b", VolumeEntryKind::File),
            entry("/a", "a", VolumeEntryKind::File),
        ];

        app.apply_event(BackendEvent::VolumeFilesListed {
            volume_id: "vol-1".to_string(),
            path: "/".to_string(),
            result: Ok(refreshed),
        });

        let browser = app.volume_browser.as_ref().expect("browser");
        let selected = browser.selected.expect("selection");
        assert_eq!(browser.entries[selected].path_slash, "/b");
    }

    #[test]
    fn file_viewer_handles_empty_utf8_and_binary() {
        let mut app = App::default();
        app.screen = Screen::Volumes;
        let mut browser = VolumeBrowserState::new("vol-1".to_string(), "vol-1".to_string());
        browser.viewer = Some(VolumeFileView::loading("/file.txt".to_string()));
        app.volume_browser = Some(browser);

        app.apply_event(BackendEvent::VolumeFileLoaded {
            volume_id: "vol-1".to_string(),
            path: "/file.txt".to_string(),
            result: Ok(Vec::new()),
        });

        let browser = app.volume_browser.as_ref().expect("browser");
        match &browser.viewer.as_ref().unwrap().content {
            VolumeFileContent::Empty => {}
            other => panic!("unexpected content: {:?}", other),
        }

        app.apply_event(BackendEvent::VolumeFileLoaded {
            volume_id: "vol-1".to_string(),
            path: "/file.txt".to_string(),
            result: Ok(b"hello\nworld".to_vec()),
        });

        let browser = app.volume_browser.as_ref().expect("browser");
        match &browser.viewer.as_ref().unwrap().content {
            VolumeFileContent::Text { content, .. } => {
                assert_eq!(content, "hello\nworld");
            }
            other => panic!("unexpected content: {:?}", other),
        }

        app.apply_event(BackendEvent::VolumeFileLoaded {
            volume_id: "vol-1".to_string(),
            path: "/file.txt".to_string(),
            result: Ok(vec![0xff, 0xfe, 0xfd]),
        });

        let browser = app.volume_browser.as_ref().expect("browser");
        match &browser.viewer.as_ref().unwrap().content {
            VolumeFileContent::Binary => {}
            other => panic!("unexpected content: {:?}", other),
        }
    }

    #[test]
    fn copy_file_queues_copy_command() {
        let mut app = App::default();
        app.screen = Screen::Volumes;
        let mut browser = VolumeBrowserState::new("vol-1".to_string(), "vol-1".to_string());
        let mut file = entry("/data.txt", "data.txt", VolumeEntryKind::File);
        file.size = 12;
        browser.entries = vec![file];
        browser.selected = Some(0);
        app.volume_browser = Some(browser);

        app.handle_key(key(KeyCode::Char('c')));

        let commands = app.take_commands();
        assert_eq!(commands.len(), 1);
        match &commands[0] {
            AppCommand::CopyVolumeFile { volume_id, path } => {
                assert_eq!(volume_id, "vol-1");
                assert_eq!(path, "/data.txt");
            }
            other => panic!("unexpected command: {:?}", other),
        }
    }

    #[test]
    fn download_directory_queues_recursive_command() {
        let mut app = App::default();
        app.screen = Screen::Volumes;
        let mut browser = VolumeBrowserState::new("vol-1".to_string(), "vol-1".to_string());
        browser.entries = vec![entry("/data", "data", VolumeEntryKind::Directory)];
        browser.selected = Some(0);
        app.volume_browser = Some(browser);

        app.handle_key(key(KeyCode::Char('d')));
        assert!(matches!(app.input, Some(InputMode::Text { .. })));

        app.handle_key(key(KeyCode::Enter));

        let commands = app.take_commands();
        assert_eq!(commands.len(), 1);
        match &commands[0] {
            AppCommand::DownloadVolumeDirectory {
                volume_id,
                path,
                local_destination,
            } => {
                assert_eq!(volume_id, "vol-1");
                assert_eq!(path, "/data");
                assert!(local_destination.is_none());
            }
            other => panic!("unexpected command: {:?}", other),
        }
    }

    #[test]
    fn download_prompt_queues_destination_for_file() {
        let mut app = App::default();
        app.screen = Screen::Volumes;
        let kind = TextKind::DownloadVolumeEntry {
            volume_id: "vol-1".to_string(),
            path: "/data.txt".to_string(),
            entry_type: VolumeEntryKind::File,
        };
        app.input = Some(InputMode::Text {
            prompt: text_prompt(&kind),
            buffer: "downloads/data.txt".to_string(),
            kind,
        });

        app.handle_key(key(KeyCode::Enter));

        let commands = app.take_commands();
        assert_eq!(commands.len(), 1);
        match &commands[0] {
            AppCommand::DownloadVolumeFile {
                volume_id,
                path,
                local_destination,
            } => {
                assert_eq!(volume_id, "vol-1");
                assert_eq!(path, "/data.txt");
                assert_eq!(local_destination.as_deref(), Some("downloads/data.txt"));
            }
            other => panic!("unexpected command: {:?}", other),
        }
    }
}
