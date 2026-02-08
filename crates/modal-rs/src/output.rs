use std::io::{self, Write};
use std::sync::{Mutex, OnceLock};

use crate::FileDescriptor;
use crate::sandbox::SandboxLogEntry;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputOptions {
    pub show_timestamps: bool,
    pub stdout_only: bool,
}

impl Default for OutputOptions {
    fn default() -> Self {
        Self {
            show_timestamps: false,
            stdout_only: true,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct OutputState {
    enabled: bool,
    options: OutputOptions,
}

#[derive(Debug, Clone)]
pub struct OutputGuard {
    previous: OutputState,
}

#[derive(Debug, Clone)]
pub struct OutputLogEntry {
    pub message: String,
    pub timestamp: f64,
    pub timestamp_ns: Option<u64>,
    pub file_descriptor: Option<FileDescriptor>,
}

static OUTPUT_STATE: OnceLock<Mutex<OutputState>> = OnceLock::new();

fn output_state() -> &'static Mutex<OutputState> {
    OUTPUT_STATE.get_or_init(|| Mutex::new(OutputState::default()))
}

pub fn enable_output() -> OutputGuard {
    enable_output_with(OutputOptions::default())
}

pub fn enable_output_with(options: OutputOptions) -> OutputGuard {
    let mut state = output_state().lock().unwrap_or_else(|err| err.into_inner());
    let previous = *state;
    *state = OutputState {
        enabled: true,
        options,
    };
    OutputGuard { previous }
}

pub fn output_enabled() -> bool {
    output_state()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .enabled
}

pub fn output_options() -> OutputOptions {
    output_state()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .options
}

impl Drop for OutputGuard {
    fn drop(&mut self) {
        let mut state = output_state().lock().unwrap_or_else(|err| err.into_inner());
        *state = self.previous;
    }
}

impl OutputLogEntry {
    pub(crate) fn from_task_logs(value: &crate::api::TaskLogs) -> Self {
        Self {
            message: value.data.clone(),
            timestamp: value.timestamp,
            timestamp_ns: if value.timestamp_ns == 0 {
                None
            } else {
                Some(value.timestamp_ns)
            },
            file_descriptor: FileDescriptor::try_from(value.file_descriptor).ok(),
        }
    }
}

impl From<&SandboxLogEntry> for OutputLogEntry {
    fn from(value: &SandboxLogEntry) -> Self {
        Self {
            message: value.message.clone(),
            timestamp: value.timestamp,
            timestamp_ns: value.timestamp_ns,
            file_descriptor: Some(match value.file_descriptor {
                crate::sandbox::SandboxLogFileDescriptor::Unspecified => {
                    FileDescriptor::Unspecified
                }
                crate::sandbox::SandboxLogFileDescriptor::Stdout => FileDescriptor::Stdout,
                crate::sandbox::SandboxLogFileDescriptor::Stderr => FileDescriptor::Stderr,
                crate::sandbox::SandboxLogFileDescriptor::Info => FileDescriptor::Info,
            }),
        }
    }
}

pub fn write_output(entry: &OutputLogEntry) -> io::Result<()> {
    let (enabled, options) = {
        let state = output_state().lock().unwrap_or_else(|err| err.into_inner());
        (state.enabled, state.options)
    };

    if !enabled {
        return Ok(());
    }

    let prefix = if options.show_timestamps {
        Some(format_timestamp(entry))
    } else {
        None
    };

    if options.stdout_only || entry.file_descriptor != Some(FileDescriptor::Stderr) {
        let mut stdout = io::stdout();
        write_entry(&mut stdout, entry, prefix.as_deref())?;
        stdout.flush()?;
    } else {
        let mut stderr = io::stderr();
        write_entry(&mut stderr, entry, prefix.as_deref())?;
        stderr.flush()?;
    }

    Ok(())
}

fn write_entry(
    writer: &mut dyn Write,
    entry: &OutputLogEntry,
    prefix: Option<&str>,
) -> io::Result<()> {
    if let Some(prefix) = prefix {
        write!(writer, "[{}] ", prefix)?;
    }
    write!(writer, "{}", entry.message)?;
    Ok(())
}

fn format_timestamp(entry: &OutputLogEntry) -> String {
    entry
        .timestamp_ns
        .map(|ns| format!("{:.6}", ns as f64 / 1_000_000_000.0))
        .unwrap_or_else(|| format!("{:.3}", entry.timestamp))
}

#[cfg(test)]
mod tests {
    use super::*;

    // These tests mutate global output state, so they must not run concurrently.
    static TEST_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

    #[test]
    fn enable_output_restores_previous_state() {
        let _lock = TEST_LOCK
            .get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|err| err.into_inner());

        let initial_enabled = output_enabled();
        let initial_options = output_options();

        {
            let _guard = enable_output_with(OutputOptions {
                show_timestamps: true,
                stdout_only: false,
            });
            assert!(output_enabled());
            assert_eq!(
                output_options(),
                OutputOptions {
                    show_timestamps: true,
                    stdout_only: false,
                }
            );
        }

        assert_eq!(output_enabled(), initial_enabled);
        assert_eq!(output_options(), initial_options);
    }

    #[test]
    fn nested_output_guards_restore_in_order() {
        let _lock = TEST_LOCK
            .get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|err| err.into_inner());

        let initial_options = output_options();

        {
            let _outer = enable_output_with(OutputOptions {
                show_timestamps: true,
                stdout_only: true,
            });
            assert_eq!(
                output_options(),
                OutputOptions {
                    show_timestamps: true,
                    stdout_only: true,
                }
            );

            {
                let _inner = enable_output_with(OutputOptions {
                    show_timestamps: false,
                    stdout_only: false,
                });
                assert_eq!(
                    output_options(),
                    OutputOptions {
                        show_timestamps: false,
                        stdout_only: false,
                    }
                );
            }

            assert_eq!(
                output_options(),
                OutputOptions {
                    show_timestamps: true,
                    stdout_only: true,
                }
            );
        }

        assert_eq!(output_options(), initial_options);
    }

    #[test]
    fn format_timestamp_prefers_ns() {
        let entry = OutputLogEntry {
            message: "test".to_string(),
            timestamp: 1.234,
            timestamp_ns: Some(1_234_000_000),
            file_descriptor: None,
        };
        assert_eq!(format_timestamp(&entry), "1.234000");

        let entry = OutputLogEntry {
            message: "test".to_string(),
            timestamp: 9.87654,
            timestamp_ns: None,
            file_descriptor: None,
        };
        assert_eq!(format_timestamp(&entry), "9.877");
    }

    #[test]
    fn from_task_logs_maps_fields() {
        let log = crate::api::TaskLogs {
            data: "hello".to_string(),
            timestamp: 42.0,
            file_descriptor: FileDescriptor::Stdout as i32,
            ..Default::default()
        };
        let entry = OutputLogEntry::from_task_logs(&log);
        assert_eq!(entry.message, "hello");
        assert_eq!(entry.timestamp, 42.0);
        assert_eq!(entry.timestamp_ns, None);
        assert_eq!(entry.file_descriptor, Some(FileDescriptor::Stdout));
    }
}
