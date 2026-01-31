//! Application state for the msh TUI.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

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
}

impl Default for App {
    fn default() -> Self {
        Self {
            running: true,
            screen: Screen::Dashboard,
            terminal_width: 80,
            terminal_height: 24,
            status_message: None,
        }
    }
}

impl App {
    pub fn handle_key(&mut self, key: KeyEvent) {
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
            _ => {}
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
}
