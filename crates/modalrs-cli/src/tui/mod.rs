use std::time::Duration;

use anyhow::{Result, anyhow};
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Wrap};
use ratatui::{DefaultTerminal, Frame};
use tokio::runtime::Handle;

use crate::context::connect;
use crate::ops::auth_config;
use crate::ops::shell::{ShellRequest, run_shell};
use crate::ops::{
    AppSummary, LogBatch, QueueSummary, SandboxSummary, VolumeSummary, app_logs_batch, app_stop,
    list_apps, list_queues, list_sandboxes, list_volumes, sandbox_logs_batch, terminate_sandbox,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResourceTab {
    Apps,
    Sandboxes,
    Queues,
    Volumes,
}

impl ResourceTab {
    const ALL: [Self; 4] = [Self::Apps, Self::Sandboxes, Self::Queues, Self::Volumes];

    fn title(self) -> &'static str {
        match self {
            Self::Apps => "Apps",
            Self::Sandboxes => "Sandboxes",
            Self::Queues => "Queues",
            Self::Volumes => "Volumes",
        }
    }

    fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|item| *item == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    fn prev(self) -> Self {
        let idx = Self::ALL.iter().position(|item| *item == self).unwrap_or(0);
        Self::ALL[(idx + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

#[derive(Debug, Clone)]
enum LogTarget {
    App {
        name: String,
        cursor: Option<String>,
    },
    Sandbox {
        id: String,
        cursor: Option<String>,
    },
}

#[derive(Debug, Clone)]
struct TuiState {
    profile: Option<String>,
    environment: Option<String>,
    current_tab: ResourceTab,
    app_index: usize,
    sandbox_index: usize,
    queue_index: usize,
    volume_index: usize,
    apps: Vec<AppSummary>,
    sandboxes: Vec<SandboxSummary>,
    queues: Vec<QueueSummary>,
    volumes: Vec<VolumeSummary>,
    detail_lines: Vec<String>,
    status: String,
    palette_open: bool,
    palette_input: String,
    log_target: Option<LogTarget>,
    should_quit: bool,
}

impl TuiState {
    fn new(profile: Option<String>, environment: Option<String>) -> Self {
        Self {
            profile,
            environment,
            current_tab: ResourceTab::Apps,
            app_index: 0,
            sandbox_index: 0,
            queue_index: 0,
            volume_index: 0,
            apps: Vec::new(),
            sandboxes: Vec::new(),
            queues: Vec::new(),
            volumes: Vec::new(),
            detail_lines: vec!["Loading...".to_string()],
            status: "Ready".to_string(),
            palette_open: false,
            palette_input: String::new(),
            log_target: None,
            should_quit: false,
        }
    }

    fn selected_app(&self) -> Option<&AppSummary> {
        self.apps.get(self.app_index)
    }

    fn selected_sandbox(&self) -> Option<&SandboxSummary> {
        self.sandboxes.get(self.sandbox_index)
    }

    fn selected_queue(&self) -> Option<&QueueSummary> {
        self.queues.get(self.queue_index)
    }

    fn selected_volume(&self) -> Option<&VolumeSummary> {
        self.volumes.get(self.volume_index)
    }

    fn selected_items(&self) -> Vec<ListItem<'static>> {
        match self.current_tab {
            ResourceTab::Apps => self
                .apps
                .iter()
                .map(|app| ListItem::new(format!("{} ({})", app.name, app.state)))
                .collect(),
            ResourceTab::Sandboxes => self
                .sandboxes
                .iter()
                .map(|sandbox| {
                    ListItem::new(format!(
                        "{} {}",
                        sandbox.id,
                        sandbox.name.clone().unwrap_or_default()
                    ))
                })
                .collect(),
            ResourceTab::Queues => self
                .queues
                .iter()
                .map(|queue| {
                    ListItem::new(format!(
                        "{} size={}",
                        queue.name.clone().unwrap_or_else(|| queue.id.clone()),
                        queue.total_size
                    ))
                })
                .collect(),
            ResourceTab::Volumes => self
                .volumes
                .iter()
                .map(|volume| {
                    ListItem::new(format!(
                        "{} {}",
                        volume.name.clone().unwrap_or_else(|| volume.id.clone()),
                        volume.version.clone().unwrap_or_default()
                    ))
                })
                .collect(),
        }
    }

    fn selected_index(&self) -> usize {
        match self.current_tab {
            ResourceTab::Apps => self.app_index,
            ResourceTab::Sandboxes => self.sandbox_index,
            ResourceTab::Queues => self.queue_index,
            ResourceTab::Volumes => self.volume_index,
        }
    }

    fn move_selection(&mut self, delta: isize) {
        let len = match self.current_tab {
            ResourceTab::Apps => self.apps.len(),
            ResourceTab::Sandboxes => self.sandboxes.len(),
            ResourceTab::Queues => self.queues.len(),
            ResourceTab::Volumes => self.volumes.len(),
        };
        if len == 0 {
            return;
        }
        let current = self.selected_index() as isize;
        let next = (current + delta).clamp(0, len.saturating_sub(1) as isize) as usize;
        match self.current_tab {
            ResourceTab::Apps => self.app_index = next,
            ResourceTab::Sandboxes => self.sandbox_index = next,
            ResourceTab::Queues => self.queue_index = next,
            ResourceTab::Volumes => self.volume_index = next,
        }
    }
}

pub async fn run(profile: Option<String>, environment: Option<String>) -> Result<()> {
    let mut state = TuiState::new(profile, environment);
    let handle = Handle::current();
    refresh_all(&handle, &mut state)?;
    let mut terminal = ratatui::init();
    let result = run_loop(&handle, &mut terminal, &mut state);
    ratatui::restore();
    result
}

fn run_loop(handle: &Handle, terminal: &mut DefaultTerminal, state: &mut TuiState) -> Result<()> {
    while !state.should_quit {
        terminal.draw(|frame| render(frame, state))?;
        if event::poll(Duration::from_millis(200))? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    handle_key(handle, terminal, state, key.code)?
                }
                _ => {}
            }
        }
        if state.log_target.is_some() {
            refresh_logs(handle, state)?;
        }
    }
    Ok(())
}

fn handle_key(
    handle: &Handle,
    terminal: &mut DefaultTerminal,
    state: &mut TuiState,
    key: KeyCode,
) -> Result<()> {
    if state.palette_open {
        match key {
            KeyCode::Esc => {
                state.palette_open = false;
                state.palette_input.clear();
            }
            KeyCode::Enter => {
                let command = std::mem::take(&mut state.palette_input);
                state.palette_open = false;
                execute_palette_command(handle, terminal, state, &command)?;
            }
            KeyCode::Backspace => {
                state.palette_input.pop();
            }
            KeyCode::Char(ch) => state.palette_input.push(ch),
            _ => {}
        }
        return Ok(());
    }

    match key {
        KeyCode::Char('q') => state.should_quit = true,
        KeyCode::Tab | KeyCode::Right => state.current_tab = state.current_tab.next(),
        KeyCode::BackTab | KeyCode::Left => state.current_tab = state.current_tab.prev(),
        KeyCode::Char('j') | KeyCode::Down => state.move_selection(1),
        KeyCode::Char('k') | KeyCode::Up => state.move_selection(-1),
        KeyCode::Char(':') => {
            state.palette_open = true;
            state.palette_input.clear();
        }
        KeyCode::Char('r') => refresh_all(handle, state)?,
        KeyCode::Char('l') => open_logs_for_selection(state),
        KeyCode::Char('s') => shell_selected_sandbox(handle, terminal, state)?,
        KeyCode::Char('x') => terminate_selected_sandbox(handle, state)?,
        KeyCode::Char('!') => stop_selected_app(handle, state)?,
        _ => {}
    }

    update_details(state);
    Ok(())
}

fn execute_palette_command(
    handle: &Handle,
    terminal: &mut DefaultTerminal,
    state: &mut TuiState,
    command: &str,
) -> Result<()> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Ok(());
    }

    if trimmed == "refresh" {
        refresh_all(handle, state)?;
        return Ok(());
    }
    if trimmed == "quit" {
        state.should_quit = true;
        return Ok(());
    }
    if trimmed == "profiles" {
        let profiles =
            tokio::task::block_in_place(|| handle.block_on(auth_config::profile_list()))?;
        state.detail_lines = profiles
            .into_iter()
            .map(|profile| {
                format!(
                    "{} {} {}",
                    if profile.active { "*" } else { " " },
                    profile.name,
                    profile.workspace
                )
            })
            .collect();
        state.status = "Loaded profile list".to_string();
        return Ok(());
    }
    if trimmed == "config" {
        let config = auth_config::config_show(state.profile.as_deref(), true)?;
        state.detail_lines = serde_json::to_string_pretty(&config)?
            .lines()
            .map(ToOwned::to_owned)
            .collect();
        state.status = "Loaded config".to_string();
        return Ok(());
    }
    if trimmed == "token" {
        let info = tokio::task::block_in_place(|| {
            handle.block_on(auth_config::token_info(state.profile.as_deref()))
        })?;
        state.detail_lines = serde_json::to_string_pretty(&info)?
            .lines()
            .map(ToOwned::to_owned)
            .collect();
        state.status = "Loaded token info".to_string();
        return Ok(());
    }
    if trimmed == "environments" {
        let (_, mut client, env_name) = connect_for_tui(handle, state)?;
        let environments = tokio::task::block_in_place(|| {
            handle.block_on(crate::ops::list_environments(&mut client))
        })?;
        state.detail_lines = environments
            .into_iter()
            .map(|environment| {
                format!(
                    "{} default={} webhook={}",
                    environment.name,
                    environment.is_default,
                    environment.webhook_suffix.unwrap_or_default()
                )
            })
            .collect();
        state.status = format!("Loaded environments for {}", env_name);
        return Ok(());
    }
    if trimmed == "secrets" {
        let (_, mut client, env_name) = connect_for_tui(handle, state)?;
        let secrets = tokio::task::block_in_place(|| {
            handle.block_on(crate::ops::list_secrets(&mut client, &env_name))
        })?;
        state.detail_lines = secrets
            .into_iter()
            .map(|secret| format!("{} {}", secret.id, secret.name.unwrap_or_default()))
            .collect();
        state.status = "Loaded secrets".to_string();
        return Ok(());
    }
    if let Some(rest) = trimmed.strip_prefix("queue-put ") {
        let value: serde_json::Value = serde_json::from_str(rest)?;
        let (_, mut client, env_name) = connect_for_tui(handle, state)?;
        let queue = state
            .selected_queue()
            .and_then(|queue| queue.name.clone())
            .ok_or_else(|| anyhow!("select a named queue first"))?;
        tokio::task::block_in_place(|| {
            handle.block_on(crate::ops::queue_put(
                &mut client,
                &env_name,
                &queue,
                &value,
                None,
            ))
        })?;
        state.status = format!("Queued payload into {queue}");
        return Ok(());
    }
    if trimmed == "queue-get" {
        let (_, mut client, env_name) = connect_for_tui(handle, state)?;
        let queue = state
            .selected_queue()
            .and_then(|queue| queue.name.clone())
            .ok_or_else(|| anyhow!("select a named queue first"))?;
        let value = tokio::task::block_in_place(|| {
            handle.block_on(crate::ops::queue_get(
                &mut client,
                &env_name,
                &queue,
                None,
                false,
                None,
            ))
        })?;
        state.detail_lines = serde_json::to_string_pretty(&value)?
            .lines()
            .map(ToOwned::to_owned)
            .collect();
        state.status = format!("Read from {queue}");
        return Ok(());
    }
    if let Some(path) = trimmed.strip_prefix("volume-ls ") {
        let (_, mut client, env_name) = connect_for_tui(handle, state)?;
        let volume = state
            .selected_volume()
            .and_then(|volume| volume.name.clone())
            .ok_or_else(|| anyhow!("select a named volume first"))?;
        let entries = tokio::task::block_in_place(|| {
            handle.block_on(crate::ops::volume_ls(
                &mut client,
                &env_name,
                &volume,
                path,
                false,
            ))
        })?;
        state.detail_lines = entries
            .into_iter()
            .map(|entry| {
                format!(
                    "{} {}",
                    if entry.file_type.is_dir() {
                        "dir"
                    } else {
                        "file"
                    },
                    entry.path
                )
            })
            .collect();
        state.status = format!("Listed {volume}:{path}");
        return Ok(());
    }
    if trimmed == "shell" {
        shell_selected_sandbox(handle, terminal, state)?;
        return Ok(());
    }

    state.status = format!("unknown command: {trimmed}");
    Ok(())
}

fn refresh_all(handle: &Handle, state: &mut TuiState) -> Result<()> {
    let (_, mut client, env_name) = connect_for_tui(handle, state)?;
    state.apps =
        tokio::task::block_in_place(|| handle.block_on(list_apps(&mut client, &env_name)))?;
    state.sandboxes = tokio::task::block_in_place(|| {
        handle.block_on(list_sandboxes(&mut client, &env_name, false))
    })?;
    state.queues =
        tokio::task::block_in_place(|| handle.block_on(list_queues(&mut client, &env_name)))?;
    state.volumes =
        tokio::task::block_in_place(|| handle.block_on(list_volumes(&mut client, &env_name)))?;
    state.status = format!("Refreshed {}", env_name);
    update_details(state);
    Ok(())
}

fn refresh_logs(handle: &Handle, state: &mut TuiState) -> Result<()> {
    let Some(target) = state.log_target.clone() else {
        return Ok(());
    };
    let (_, mut client, env_name) = connect_for_tui(handle, state)?;
    match target {
        LogTarget::App { name, cursor } => {
            let batch = tokio::task::block_in_place(|| {
                handle.block_on(app_logs_batch(
                    &mut client,
                    &env_name,
                    &name,
                    cursor.clone(),
                ))
            })?;
            push_log_batch(state, batch, |next_cursor| LogTarget::App {
                name,
                cursor: next_cursor,
            });
        }
        LogTarget::Sandbox { id, cursor } => {
            let batch = tokio::task::block_in_place(|| {
                handle.block_on(sandbox_logs_batch(&mut client, &id, cursor.clone()))
            })?;
            push_log_batch(state, batch, |next_cursor| LogTarget::Sandbox {
                id,
                cursor: next_cursor,
            });
        }
    }
    Ok(())
}

fn push_log_batch<F>(state: &mut TuiState, batch: LogBatch, build_target: F)
where
    F: FnOnce(Option<String>) -> LogTarget,
{
    for entry in batch.entries {
        state.detail_lines.push(format!(
            "[{}] {}",
            entry.file_descriptor,
            entry.message.trim_end()
        ));
    }
    if batch.eof {
        state.log_target = None;
        state.status = "Log stream reached EOF".to_string();
    } else {
        state.log_target = Some(build_target(batch.next_cursor));
        state.status = "Streaming logs".to_string();
    }
}

fn open_logs_for_selection(state: &mut TuiState) {
    match state.current_tab {
        ResourceTab::Apps => {
            if let Some(app) = state.selected_app().cloned() {
                state.detail_lines.clear();
                state.log_target = Some(LogTarget::App {
                    name: app.name.clone(),
                    cursor: None,
                });
                state.status = format!("Streaming logs for {}", app.name);
            }
        }
        ResourceTab::Sandboxes => {
            if let Some(sandbox) = state.selected_sandbox().cloned() {
                state.detail_lines.clear();
                state.log_target = Some(LogTarget::Sandbox {
                    id: sandbox.id.clone(),
                    cursor: None,
                });
                state.status = format!("Streaming logs for {}", sandbox.id);
            }
        }
        _ => {}
    }
}

fn shell_selected_sandbox(
    handle: &Handle,
    _terminal: &mut DefaultTerminal,
    state: &mut TuiState,
) -> Result<()> {
    let sandbox = state
        .selected_sandbox()
        .ok_or_else(|| anyhow!("select a sandbox first"))?;
    let (_, mut client, _) = connect_for_tui(handle, state)?;
    let request = ShellRequest {
        sandbox_id: sandbox.id.clone(),
        command: vec!["/bin/bash".to_string()],
        cmd_provided: false,
        pty: true,
        task_wait_timeout_secs: 50.0,
    };
    ratatui::restore();
    let shell_result =
        tokio::task::block_in_place(|| handle.block_on(run_shell(&mut client, request)));
    let _ = shell_result.as_ref();
    let _ = ratatui::init();
    state.status = format!("Returned from shell for {}", sandbox.id);
    shell_result
}

fn terminate_selected_sandbox(handle: &Handle, state: &mut TuiState) -> Result<()> {
    let sandbox = state
        .selected_sandbox()
        .ok_or_else(|| anyhow!("select a sandbox first"))?;
    let (_, mut client, _) = connect_for_tui(handle, state)?;
    tokio::task::block_in_place(|| handle.block_on(terminate_sandbox(&mut client, &sandbox.id)))?;
    state.status = format!("Terminated {}", sandbox.id);
    refresh_all(handle, state)
}

fn stop_selected_app(handle: &Handle, state: &mut TuiState) -> Result<()> {
    let app = state
        .selected_app()
        .ok_or_else(|| anyhow!("select an app first"))?;
    let (_, mut client, env_name) = connect_for_tui(handle, state)?;
    tokio::task::block_in_place(|| handle.block_on(app_stop(&mut client, &env_name, &app.name)))?;
    state.status = format!("Stopped {}", app.name);
    refresh_all(handle, state)
}

fn connect_for_tui(
    handle: &Handle,
    state: &TuiState,
) -> Result<(Option<String>, modal_rs::ModalClient, String)> {
    let (client, runtime) = tokio::task::block_in_place(|| {
        handle.block_on(connect(
            state.profile.as_deref(),
            state.environment.as_deref(),
        ))
    })?;
    Ok((Some(runtime.profile), client, runtime.environment))
}

fn update_details(state: &mut TuiState) {
    if state.log_target.is_some() {
        return;
    }

    state.detail_lines = match state.current_tab {
        ResourceTab::Apps => state
            .selected_app()
            .map(|app| {
                vec![
                    format!("id: {}", app.id),
                    format!("name: {}", app.name),
                    format!("state: {}", app.state),
                    format!("tasks: {}", app.running_tasks),
                ]
            })
            .unwrap_or_else(|| vec!["No app selected".to_string()]),
        ResourceTab::Sandboxes => state
            .selected_sandbox()
            .map(|sandbox| {
                vec![
                    format!("id: {}", sandbox.id),
                    format!("name: {}", sandbox.name.clone().unwrap_or_default()),
                    format!("task: {}", sandbox.task_id.clone().unwrap_or_default()),
                    format!("image: {}", sandbox.image_id.clone().unwrap_or_default()),
                ]
            })
            .unwrap_or_else(|| vec!["No sandbox selected".to_string()]),
        ResourceTab::Queues => state
            .selected_queue()
            .map(|queue| {
                vec![
                    format!("id: {}", queue.id),
                    format!("name: {}", queue.name.clone().unwrap_or_default()),
                    format!("partitions: {}", queue.num_partitions),
                    format!("total_size: {}", queue.total_size),
                ]
            })
            .unwrap_or_else(|| vec!["No queue selected".to_string()]),
        ResourceTab::Volumes => state
            .selected_volume()
            .map(|volume| {
                vec![
                    format!("id: {}", volume.id),
                    format!("name: {}", volume.name.clone().unwrap_or_default()),
                    format!("version: {}", volume.version.clone().unwrap_or_default()),
                    format!("read_only: {}", volume.read_only),
                ]
            })
            .unwrap_or_else(|| vec!["No volume selected".to_string()]),
    };
}

fn render(frame: &mut Frame, state: &TuiState) {
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .split(frame.area());
    let [header, body, footer] = [layout[0], layout[1], layout[2]];
    let body_layout = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(28), Constraint::Min(40)])
        .split(body);
    let [nav, detail] = [body_layout[0], body_layout[1]];

    let tabs = ResourceTab::ALL
        .iter()
        .map(|tab| {
            let mut title = tab.title().to_string();
            if *tab == state.current_tab {
                title.push_str(" *");
            }
            title
        })
        .collect::<Vec<_>>()
        .join(" | ");
    frame.render_widget(
        Paragraph::new(format!(
            "profile={} environment={} {}",
            state
                .profile
                .clone()
                .unwrap_or_else(|| "default".to_string()),
            state
                .environment
                .clone()
                .unwrap_or_else(|| "main".to_string()),
            tabs
        )),
        header,
    );

    let list = List::new(state.selected_items()).block(
        Block::default()
            .borders(Borders::ALL)
            .title(state.current_tab.title()),
    );
    frame.render_widget(list, nav);

    let detail_text = state
        .detail_lines
        .iter()
        .map(|line| Line::from(line.clone()))
        .collect::<Vec<_>>();
    let detail_widget = Paragraph::new(detail_text)
        .block(Block::default().borders(Borders::ALL).title("Details"))
        .wrap(Wrap { trim: false });
    frame.render_widget(detail_widget, detail);

    frame.render_widget(
        Paragraph::new(
            "Tab move  j/k select  l logs  s shell  x terminate  ! stop app  : palette  q quit",
        )
        .block(Block::default().borders(Borders::TOP)),
        footer,
    );

    if state.palette_open {
        render_palette(frame, state.palette_input.as_str());
    }
}

fn render_palette(frame: &mut Frame, input: &str) {
    let popup = centered_rect(70, 20, frame.area());
    frame.render_widget(Clear, popup);
    let block = Block::default()
        .title("Command Palette")
        .borders(Borders::ALL)
        .border_style(Style::default().add_modifier(Modifier::BOLD));
    let content = Paragraph::new(vec![
        Line::from("refresh | quit | profiles | config | token | environments | secrets"),
        Line::from("queue-get | queue-put {json} | volume-ls /path | shell"),
        Line::from(format!("> {input}")),
    ])
    .block(block)
    .wrap(Wrap { trim: false });
    frame.render_widget(content, popup);
}

fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);
    let horizontal = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1]);
    horizontal[1]
}

#[cfg(test)]
mod tests {
    use super::{ResourceTab, TuiState, render};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    #[test]
    fn tab_navigation_wraps() {
        assert_eq!(ResourceTab::Apps.next(), ResourceTab::Sandboxes);
        assert_eq!(ResourceTab::Apps.prev(), ResourceTab::Volumes);
    }

    #[test]
    fn render_draws_without_panicking() {
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).expect("terminal");
        let mut state = TuiState::new(Some("default".to_string()), Some("main".to_string()));
        state.apps.push(crate::ops::AppSummary {
            id: "ap-1".to_string(),
            name: "demo".to_string(),
            environment: "main".to_string(),
            description: None,
            state: "DEPLOYED".to_string(),
            created_at: None,
            stopped_at: None,
            running_tasks: 1,
        });
        terminal.draw(|frame| render(frame, &state)).expect("draw");
    }
}
