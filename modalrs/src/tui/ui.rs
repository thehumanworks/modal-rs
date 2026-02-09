//! UI rendering for the modalrs TUI.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Paragraph, Row, Table, TableState, Tabs},
};

use super::app::{App, InputMode, Screen, VolumeFileContent};

pub fn render(app: &App, frame: &mut Frame) {
    let chunks = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .split(frame.area());

    render_header(app, frame, chunks[0]);
    render_body(app, frame, chunks[1]);
    render_footer(app, frame, chunks[2]);
}

fn render_header(app: &App, frame: &mut Frame, area: Rect) {
    let titles: Vec<Line> = [
        Screen::Dashboard,
        Screen::Sandboxes,
        Screen::Volumes,
        Screen::Logs,
    ]
    .iter()
    .map(|s| Line::from(s.title()))
    .collect();

    let selected = match app.screen {
        Screen::Dashboard => 0,
        Screen::Sandboxes => 1,
        Screen::Volumes => 2,
        Screen::Logs => 3,
        Screen::Tunnels => 1, // Tunnels is a sub-view of Sandboxes
        Screen::Help => 0,
    };

    let tabs = Tabs::new(titles)
        .block(Block::default().borders(Borders::ALL).title("modalrs"))
        .select(selected)
        .style(Style::default().fg(Color::White))
        .highlight_style(
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        );

    frame.render_widget(tabs, area);
}

fn render_body(app: &App, frame: &mut Frame, area: Rect) {
    match app.screen {
        Screen::Dashboard => frame.render_widget(render_dashboard(), area),
        Screen::Sandboxes => render_sandboxes(app, frame, area),
        Screen::Volumes => render_volumes(app, frame, area),
        Screen::Logs => frame.render_widget(render_logs_placeholder(), area),
        Screen::Tunnels => render_tunnels(app, frame, area),
        Screen::Help => frame.render_widget(render_help(), area),
    }
}

fn render_footer(app: &App, frame: &mut Frame, area: Rect) {
    let footer = if let Some(input) = &app.input {
        let prompt = match input {
            InputMode::Confirm { prompt, .. } => prompt.clone(),
            InputMode::Text { prompt, buffer, .. } => format!("{prompt} {buffer}_"),
        };
        Paragraph::new(prompt).style(Style::default().fg(Color::Yellow))
    } else {
        let hints = match app.screen {
            Screen::Dashboard => "1-4: switch tabs | q: quit | ?: help",
            Screen::Sandboxes => {
                "r: refresh | j/k: move | enter: shell | t: tunnels | x: terminate | X: terminate all | q: quit"
            }
            Screen::Tunnels => "r: refresh | j/k: move | c: copy URL | q/esc: back",
            Screen::Volumes => {
                if let Some(browser) = &app.volume_browser {
                    if browser.viewer.is_some() {
                        "c: copy | d: download | j/k: scroll | left/backspace: back | esc: volumes | q: quit"
                    } else {
                        "c: copy | d: download | enter: open | j/k: move | r: refresh | left/backspace: up | esc: volumes | q: quit"
                    }
                } else {
                    "r: refresh | j/k: move | enter: browse | g: download | x: delete | X: delete all | q: quit"
                }
            }
            Screen::Logs => "q: quit | ?: help",
            Screen::Help => "q: close help",
        };
        let status = app.status_message.as_deref();
        let text = match status {
            Some(msg) if !msg.is_empty() => format!("{hints} | {msg}"),
            _ => hints.to_string(),
        };
        Paragraph::new(text).style(Style::default().fg(Color::DarkGray))
    };

    frame.render_widget(footer, area);
}

fn render_dashboard() -> Paragraph<'static> {
    let text = vec![
        Line::from(""),
        Line::from(Span::styled(
            "  Modal Rust CLI (modalrs)",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from("  Welcome to modalrs - an interactive Modal management tool."),
        Line::from(""),
        Line::from("  Quick Actions:"),
        Line::from("    s  View sandboxes"),
        Line::from("    v  View volumes"),
        Line::from("    l  View logs"),
        Line::from("    ?  Show help"),
        Line::from(""),
    ];

    Paragraph::new(text).block(Block::default().borders(Borders::ALL).title("Dashboard"))
}

fn render_sandboxes(app: &App, frame: &mut Frame, area: Rect) {
    if app.sandboxes_loading {
        let block = Block::default().borders(Borders::ALL).title("Sandboxes");
        frame.render_widget(Paragraph::new("  Loading sandboxes...").block(block), area);
        return;
    }

    if app.sandboxes.is_empty() {
        let block = Block::default().borders(Borders::ALL).title("Sandboxes");
        frame.render_widget(
            Paragraph::new("  No sandboxes found. Press r to refresh.").block(block),
            area,
        );
        return;
    }

    let rows = app
        .sandboxes
        .iter()
        .map(|row| Row::new(vec![row.name.clone(), row.id.clone()]));

    let mut state = TableState::default();
    state.select(app.sandboxes_selected);

    let table = Table::new(
        rows,
        [Constraint::Percentage(40), Constraint::Percentage(60)],
    )
    .header(
        Row::new(vec!["Name", "ID"]).style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
    )
    .block(Block::default().borders(Borders::ALL).title("Sandboxes"))
    .row_highlight_style(
        Style::default()
            .bg(Color::DarkGray)
            .add_modifier(Modifier::BOLD),
    )
    .column_spacing(2);

    frame.render_stateful_widget(table, area, &mut state);
}

fn render_volumes(app: &App, frame: &mut Frame, area: Rect) {
    if let Some(browser) = &app.volume_browser {
        render_volume_browser(app, browser, frame, area);
        return;
    }

    if app.volumes_loading {
        let block = Block::default().borders(Borders::ALL).title("Volumes");
        frame.render_widget(Paragraph::new("  Loading volumes...").block(block), area);
        return;
    }

    if app.volumes.is_empty() {
        let block = Block::default().borders(Borders::ALL).title("Volumes");
        frame.render_widget(
            Paragraph::new("  No volumes found. Press r to refresh.").block(block),
            area,
        );
        return;
    }

    let rows = app
        .volumes
        .iter()
        .map(|row| Row::new(vec![row.name.clone(), row.id.clone()]));

    let mut state = TableState::default();
    state.select(app.volumes_selected);

    let table = Table::new(
        rows,
        [Constraint::Percentage(40), Constraint::Percentage(60)],
    )
    .header(
        Row::new(vec!["Name", "ID"]).style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
    )
    .block(Block::default().borders(Borders::ALL).title("Volumes"))
    .row_highlight_style(
        Style::default()
            .bg(Color::DarkGray)
            .add_modifier(Modifier::BOLD),
    )
    .column_spacing(2);

    frame.render_stateful_widget(table, area, &mut state);
}

fn render_volume_browser(
    _app: &App,
    browser: &super::app::VolumeBrowserState,
    frame: &mut Frame,
    area: Rect,
) {
    if let Some(viewer) = &browser.viewer {
        render_volume_viewer(_app, browser, viewer, frame, area);
        return;
    }

    let title = format!(
        "Volume: {} {}",
        browser.volume_name,
        browser.current_path_slash()
    );

    if browser.loading && browser.entries.is_empty() {
        let block = Block::default().borders(Borders::ALL).title(title);
        frame.render_widget(Paragraph::new("  Loading entries...").block(block), area);
        return;
    }

    if browser.entries.is_empty() {
        let block = Block::default().borders(Borders::ALL).title(title);
        frame.render_widget(Paragraph::new("  Empty directory.").block(block), area);
        return;
    }

    let rows = browser.entries.iter().map(|entry| {
        let mut name = entry.name.clone();
        let size = if entry.is_dir() {
            name.push('/');
            "<DIR>".to_string()
        } else {
            entry.size.to_string()
        };
        Row::new(vec![name, size])
    });

    let mut state = TableState::default();
    state.select(browser.selected);

    let table = Table::new(
        rows,
        [Constraint::Percentage(70), Constraint::Percentage(30)],
    )
    .header(
        Row::new(vec!["Name", "Size"]).style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
    )
    .block(Block::default().borders(Borders::ALL).title(title))
    .row_highlight_style(
        Style::default()
            .bg(Color::DarkGray)
            .add_modifier(Modifier::BOLD),
    )
    .column_spacing(2);

    frame.render_stateful_widget(table, area, &mut state);
}

fn render_volume_viewer(
    _app: &App,
    browser: &super::app::VolumeBrowserState,
    viewer: &super::app::VolumeFileView,
    frame: &mut Frame,
    area: Rect,
) {
    let title = format!("{}: {}", browser.volume_name, viewer.path);

    let text = match &viewer.content {
        VolumeFileContent::Loading => Text::from("  Loading file..."),
        VolumeFileContent::Empty => Text::from("  File is empty."),
        VolumeFileContent::Binary => Text::from("  Binary content not displayed."),
        VolumeFileContent::TooLarge { size, limit } => Text::from(format!(
            "  File too large to preview ({} bytes > {} bytes).",
            size, limit
        )),
        VolumeFileContent::Error(err) => Text::from(format!("  {}", err)),
        VolumeFileContent::Text { content, truncated } => {
            let mut lines: Vec<Line> = content.lines().map(Line::from).collect();
            if content.ends_with('\n') {
                lines.push(Line::from(""));
            }
            if *truncated {
                lines.push(Line::from(""));
                lines.push(Line::from("[truncated]"));
            }
            Text::from(lines)
        }
    };

    let paragraph = Paragraph::new(text)
        .block(Block::default().borders(Borders::ALL).title(title))
        .scroll((viewer.scroll, 0));

    frame.render_widget(paragraph, area);
}

fn render_logs_placeholder() -> Paragraph<'static> {
    Paragraph::new("  Log output will stream here.\n\n  (Not yet implemented)")
        .block(Block::default().borders(Borders::ALL).title("Logs"))
}

fn render_tunnels(app: &App, frame: &mut Frame, area: Rect) {
    let title = if let Some(id) = &app.current_sandbox_id {
        format!("Tunnels: {}", id)
    } else {
        "Tunnels".to_string()
    };

    if app.tunnels_loading {
        let block = Block::default().borders(Borders::ALL).title(title);
        frame.render_widget(Paragraph::new("  Loading tunnels...").block(block), area);
        return;
    }

    if app.tunnels.is_empty() {
        let block = Block::default().borders(Borders::ALL).title(title);
        frame.render_widget(
            Paragraph::new("  No tunnels found. Press r to refresh.").block(block),
            area,
        );
        return;
    }

    let rows = app.tunnels.iter().map(|t| {
        Row::new(vec![
            t.container_port.to_string(),
            t.host.clone(),
            t.port.to_string(),
            t.unencrypted_host
                .clone()
                .unwrap_or_else(|| "-".to_string()),
            t.unencrypted_port
                .map(|p| p.to_string())
                .unwrap_or_else(|| "-".to_string()),
        ])
    });

    let mut state = TableState::default();
    state.select(app.tunnels_selected);

    let table = Table::new(
        rows,
        [
            Constraint::Length(10),     // Container Port
            Constraint::Percentage(30), // Host
            Constraint::Length(6),      // Port
            Constraint::Percentage(30), // Unencrypted Host
            Constraint::Length(10),     // Unencrypted Port
        ],
    )
    .header(
        Row::new(vec![
            "Cont. Port",
            "Host",
            "Port",
            "Unenc. Host",
            "Unenc. Port",
        ])
        .style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
    )
    .block(Block::default().borders(Borders::ALL).title(title))
    .row_highlight_style(
        Style::default()
            .bg(Color::DarkGray)
            .add_modifier(Modifier::BOLD),
    )
    .column_spacing(2);

    frame.render_stateful_widget(table, area, &mut state);
}

fn render_help() -> Paragraph<'static> {
    let text = vec![
        Line::from(""),
        Line::from(Span::styled(
            "  Keyboard Shortcuts",
            Style::default().add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from("  Navigation:"),
        Line::from("    1, d     Dashboard"),
        Line::from("    2, s     Sandboxes"),
        Line::from("    3, v     Volumes"),
        Line::from("    4, l     Logs"),
        Line::from(""),
        Line::from("  Sandboxes:"),
        Line::from("    r        Refresh list"),
        Line::from("    j/k      Move selection"),
        Line::from("    Enter    Open shell"),
        Line::from("    t        View tunnels"),
        Line::from("    x        Terminate sandbox"),
        Line::from("    X        Terminate all sandboxes"),
        Line::from(""),
        Line::from("  Tunnels:"),
        Line::from("    r        Refresh list"),
        Line::from("    j/k      Move selection"),
        Line::from("    c        Copy URL"),
        Line::from("    q/Esc    Back to sandboxes"),
        Line::from(""),
        Line::from("  Volumes:"),
        Line::from("    r        Refresh list"),
        Line::from("    j/k      Move selection"),
        Line::from("    Enter    Browse volume"),
        Line::from("    g        Download file"),
        Line::from("    x        Delete volume"),
        Line::from("    X        Delete all volumes"),
        Line::from("    left/bs  Parent directory (in browser)"),
        Line::from("    Enter    Open dir/file (in browser)"),
        Line::from("    Esc      Back to volumes list (in browser)"),
        Line::from(""),
        Line::from("  General:"),
        Line::from("    ?        Show this help"),
        Line::from("    q, Esc   Quit / close help"),
        Line::from("    Ctrl+c   Force quit"),
        Line::from(""),
    ];

    Paragraph::new(text).block(Block::default().borders(Borders::ALL).title("Help"))
}
