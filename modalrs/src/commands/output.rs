use std::fmt::Display;
use std::io::IsTerminal;

use owo_colors::{OwoColorize, Stream};

#[derive(Clone, Copy, Debug)]
pub struct OutputStyle {
    stream: Stream,
}

impl OutputStyle {
    pub fn stdout() -> Self {
        Self {
            stream: Stream::Stdout,
        }
    }

    pub fn stderr() -> Self {
        Self {
            stream: Stream::Stderr,
        }
    }

    pub fn is_tty(&self) -> bool {
        match self.stream {
            Stream::Stdout => std::io::stdout().is_terminal(),
            Stream::Stderr => std::io::stderr().is_terminal(),
        }
    }

    pub fn header(&self, text: &str) -> String {
        format!(
            "{}",
            text.if_supports_color(self.stream, |t| t.bold().bright_blue().to_string())
        )
    }

    pub fn header_with_count(&self, title: &str, count: usize) -> String {
        self.header(&format!("{title} ({count})"))
    }

    pub fn section(&self, text: &str) -> String {
        format!(
            "{}",
            text.if_supports_color(self.stream, |t| t.bold().bright_white().to_string())
        )
    }

    pub fn accent(&self, text: &str) -> String {
        format!(
            "{}",
            text.if_supports_color(self.stream, |t| t.bright_cyan().to_string())
        )
    }

    pub fn success(&self, text: &str) -> String {
        format!(
            "{}",
            text.if_supports_color(self.stream, |t| t.bold().green().to_string())
        )
    }

    pub fn warning(&self, text: &str) -> String {
        format!(
            "{}",
            text.if_supports_color(self.stream, |t| t.bold().yellow().to_string())
        )
    }

    pub fn error(&self, text: &str) -> String {
        format!(
            "{}",
            text.if_supports_color(self.stream, |t| t.bold().red().to_string())
        )
    }

    pub fn subtle(&self, text: &str) -> String {
        format!(
            "{}",
            text.if_supports_color(self.stream, |t| t.dimmed().to_string())
        )
    }

    pub fn separator(&self) -> String {
        self.subtle(&"-".repeat(48))
    }

    pub fn kv(&self, label: &str, value: impl Display) -> String {
        let label = format!(
            "{}",
            label.if_supports_color(self.stream, |t| t.bold().bright_white().to_string())
        );
        format!("{label}: {value}")
    }

    pub fn bullet(&self, text: impl Display) -> String {
        let prefix = format!(
            "{}",
            "-".if_supports_color(self.stream, |t| t.dimmed().to_string())
        );
        format!("{prefix} {text}")
    }
}
