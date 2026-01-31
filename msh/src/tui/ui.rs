//! UI rendering for the msh TUI.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Tabs},
};

use super::app::{App, Screen};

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
        Screen::Help => 0,
    };

    let tabs = Tabs::new(titles)
        .block(Block::default().borders(Borders::ALL).title("msh"))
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
    let content = match app.screen {
        Screen::Dashboard => render_dashboard(),
        Screen::Sandboxes => render_sandboxes_placeholder(),
        Screen::Volumes => render_volumes_placeholder(),
        Screen::Logs => render_logs_placeholder(),
        Screen::Help => render_help(),
    };

    frame.render_widget(content, area);
}

fn render_footer(app: &App, frame: &mut Frame, area: Rect) {
    let status = app.status_message.as_deref().unwrap_or("");
    let hints = if status.is_empty() {
        "1-4: switch tabs | q: quit | ?: help"
    } else {
        status
    };

    let footer = Paragraph::new(hints).style(Style::default().fg(Color::DarkGray));

    frame.render_widget(footer, area);
}

fn render_dashboard() -> Paragraph<'static> {
    let text = vec![
        Line::from(""),
        Line::from(Span::styled(
            "  Modal Shell (msh)",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from("  Welcome to msh - an interactive Modal management tool."),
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

fn render_sandboxes_placeholder() -> Paragraph<'static> {
    Paragraph::new("  Sandboxes list will appear here.\n\n  (Not yet implemented)")
        .block(Block::default().borders(Borders::ALL).title("Sandboxes"))
}

fn render_volumes_placeholder() -> Paragraph<'static> {
    Paragraph::new("  Volumes list will appear here.\n\n  (Not yet implemented)")
        .block(Block::default().borders(Borders::ALL).title("Volumes"))
}

fn render_logs_placeholder() -> Paragraph<'static> {
    Paragraph::new("  Log output will stream here.\n\n  (Not yet implemented)")
        .block(Block::default().borders(Borders::ALL).title("Logs"))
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
        Line::from("  General:"),
        Line::from("    ?        Show this help"),
        Line::from("    q, Esc   Quit / close help"),
        Line::from("    Ctrl+c   Force quit"),
        Line::from(""),
    ];

    Paragraph::new(text).block(Block::default().borders(Borders::ALL).title("Help"))
}
