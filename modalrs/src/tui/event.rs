//! Event handling for the modalrs TUI.
//!
//! Provides an event handler that polls for terminal events with tick-based
//! timeouts to support idle CPU throttling.

use std::time::Duration;

use crossterm::event::{self, KeyEvent};

pub enum Event {
    Tick,
    Key(KeyEvent),
    Resize(u16, u16),
}

pub struct EventHandler {
    tick_rate: Duration,
}

impl EventHandler {
    pub fn new(tick_rate_ms: u64) -> Self {
        Self {
            tick_rate: Duration::from_millis(tick_rate_ms),
        }
    }

    pub fn next_blocking(&self) -> Event {
        if event::poll(self.tick_rate).unwrap_or(false)
            && let Ok(evt) = event::read()
        {
            match evt {
                event::Event::Key(key) if key.kind == event::KeyEventKind::Press => {
                    return Event::Key(key);
                }
                event::Event::Resize(width, height) => {
                    return Event::Resize(width, height);
                }
                _ => {}
            }
        }
        Event::Tick
    }
}
