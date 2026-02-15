use crate::state::ProjectState;
use crossterm::{
    event::{self, KeyCode, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    prelude::*,
    widgets::{Block, Borders, List, ListItem, Paragraph},
};
use std::io;
use std::path::Path;

pub fn run_tui(project_path: &Path) -> anyhow::Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let res = run_app(&mut terminal, project_path)?;

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    Ok(res)
}

fn run_app<B: Backend>(terminal: &mut Terminal<B>, path: &Path) -> io::Result<()> {
    loop {
        let state = ProjectState::load(path).unwrap_or_default();

        terminal.draw(|f| {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(3),
                    Constraint::Min(1),
                    Constraint::Length(3),
                ])
                .split(f.size());

            let title = Paragraph::new(format!("ASI Project: {}", path.display()))
                .block(Block::default().borders(Borders::ALL).title("Info"))
                .style(Style::default().fg(Color::Cyan));
            f.render_widget(title, chunks[0]);

            let items: Vec<ListItem> = state
                .sandboxes
                .iter()
                .rev()
                .map(|s| {
                    ListItem::new(format!(
                        "ID: {} | Img: {} | Status: {} | Created: {}",
                        s.id,
                        s.image_type,
                        s.status,
                        s.created_at.format("%H:%M:%S")
                    ))
                })
                .collect();

            let list = List::new(items).block(
                Block::default()
                    .title("Active Sandboxes")
                    .borders(Borders::ALL),
            );
            f.render_widget(list, chunks[1]);

            let help =
                Paragraph::new("Press 'q' to quit").block(Block::default().borders(Borders::ALL));
            f.render_widget(help, chunks[2]);
        })?;

        if event::poll(std::time::Duration::from_millis(250))? {
            if let event::Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press && key.code == KeyCode::Char('q') {
                    return Ok(());
                }
            }
        }
    }
}
