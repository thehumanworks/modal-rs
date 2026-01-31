//! TUI module for msh - Modal Shell interactive interface.

mod app;
mod event;
mod ui;

pub use app::App;
pub use event::{Event, EventHandler};

use anyhow::Result;
use ratatui::DefaultTerminal;

pub fn run() -> Result<()> {
    let app = App::default();
    ratatui::run(|terminal| run_app(terminal, app))
        .map_err(|e| anyhow::anyhow!("TUI error: {}", e))
}

fn run_app(terminal: &mut DefaultTerminal, mut app: App) -> std::io::Result<()> {
    let events = EventHandler::new(250);

    while app.running {
        terminal.draw(|frame| ui::render(&app, frame))?;

        match events.next_blocking() {
            Event::Tick => {}
            Event::Key(key_event) => app.handle_key(key_event),
            Event::Resize(width, height) => {
                app.resize(width, height);
            }
        }
    }

    Ok(())
}
