use std::io::{self, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::api::{FileDescriptor, TaskLogs};

/// Options for configuring output streaming.
#[derive(Debug, Clone, Default)]
pub struct OutputOptions {
    /// Prefix log lines with timestamps when available.
    pub show_timestamps: bool,
}

/// RAII guard that keeps output streaming enabled for its lifetime.
pub struct OutputGuard {
    state: &'static OutputState,
}

struct OutputState {
    manager: Mutex<Option<Arc<OutputManager>>>,
    ref_count: AtomicUsize,
}

static OUTPUT_STATE: OnceLock<OutputState> = OnceLock::new();

/// Enable streaming output from Modal tasks while the guard is alive.
pub fn enable_output(options: OutputOptions) -> OutputGuard {
    enable_output_with_writers(options, Box::new(io::stdout()), Box::new(io::stderr()))
}

fn enable_output_with_writers(
    options: OutputOptions,
    stdout: Box<dyn Write + Send>,
    stderr: Box<dyn Write + Send>,
) -> OutputGuard {
    let state = OUTPUT_STATE.get_or_init(|| OutputState {
        manager: Mutex::new(None),
        ref_count: AtomicUsize::new(0),
    });
    let previous = state.ref_count.fetch_add(1, Ordering::SeqCst);
    if previous == 0 {
        let manager = OutputManager::new(options, stdout, stderr);
        let mut slot = state.manager.lock().expect("output manager lock poisoned");
        *slot = Some(Arc::new(manager));
    }
    OutputGuard { state }
}

impl Drop for OutputGuard {
    fn drop(&mut self) {
        let previous = self.state.ref_count.fetch_sub(1, Ordering::SeqCst);
        if previous == 1
            && let Ok(mut slot) = self.state.manager.lock()
        {
            *slot = None;
        }
    }
}

pub(crate) fn output_manager() -> Option<Arc<OutputManager>> {
    OUTPUT_STATE
        .get()
        .and_then(|state| state.manager.lock().ok()?.as_ref().cloned())
}

pub(crate) struct OutputManager {
    stdout: Mutex<Box<dyn Write + Send>>,
    stderr: Mutex<Box<dyn Write + Send>>,
    stdout_buffer: Mutex<LineBuffer>,
    stderr_buffer: Mutex<LineBuffer>,
    show_timestamps: bool,
}

impl OutputManager {
    fn new(
        options: OutputOptions,
        stdout: Box<dyn Write + Send>,
        stderr: Box<dyn Write + Send>,
    ) -> Self {
        Self {
            stdout: Mutex::new(stdout),
            stderr: Mutex::new(stderr),
            stdout_buffer: Mutex::new(LineBuffer::default()),
            stderr_buffer: Mutex::new(LineBuffer::default()),
            show_timestamps: options.show_timestamps,
        }
    }

    pub(crate) fn write_task_logs(&self, logs: &[TaskLogs]) {
        for log in logs {
            if log.data.is_empty() {
                continue;
            }
            let file_descriptor = FileDescriptor::try_from(log.file_descriptor)
                .unwrap_or(FileDescriptor::Unspecified);
            if matches!(file_descriptor, FileDescriptor::Info) {
                continue;
            }
            let prefix = if self.show_timestamps {
                format_timestamp(log)
                    .map(|ts| format!("[{}] ", ts))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            match file_descriptor {
                FileDescriptor::Stderr => {
                    self.write_with_buffer(&self.stderr, &self.stderr_buffer, log, &prefix)
                }
                _ => self.write_with_buffer(&self.stdout, &self.stdout_buffer, log, &prefix),
            }
        }
    }

    pub(crate) fn flush(&self) {
        self.flush_buffer(&self.stdout, &self.stdout_buffer);
        self.flush_buffer(&self.stderr, &self.stderr_buffer);
    }

    fn write_with_buffer(
        &self,
        writer: &Mutex<Box<dyn Write + Send>>,
        buffer: &Mutex<LineBuffer>,
        log: &TaskLogs,
        prefix: &str,
    ) {
        let lines = {
            let mut buffer = buffer.lock().expect("output buffer lock poisoned");
            buffer.push(&log.data, prefix)
        };
        if lines.is_empty() {
            return;
        }
        let mut writer = writer.lock().expect("output writer lock poisoned");
        for line in lines {
            let _ = writer.write_all(line.as_bytes());
        }
        let _ = writer.flush();
    }

    fn flush_buffer(&self, writer: &Mutex<Box<dyn Write + Send>>, buffer: &Mutex<LineBuffer>) {
        let leftover = {
            let mut buffer = buffer.lock().expect("output buffer lock poisoned");
            buffer.flush()
        };
        if let Some(leftover) = leftover {
            let mut writer = writer.lock().expect("output writer lock poisoned");
            let _ = writer.write_all(leftover.as_bytes());
            let _ = writer.flush();
        }
    }
}

#[derive(Default)]
struct LineBuffer {
    pending: String,
    last_prefix: String,
}

impl LineBuffer {
    fn push(&mut self, data: &str, prefix: &str) -> Vec<String> {
        self.last_prefix = prefix.to_string();
        if data.is_empty() && self.pending.is_empty() {
            return Vec::new();
        }

        let mut combined = String::new();
        combined.push_str(&self.pending);
        combined.push_str(data);

        let normalized = combined.replace("\r\n", "\n").replace('\r', "\n");
        let mut parts: Vec<&str> = normalized.split('\n').collect();
        let has_trailing_newline = normalized.ends_with('\n');

        if has_trailing_newline {
            self.pending.clear();
        } else {
            self.pending = parts.pop().unwrap_or("").to_string();
        }

        let mut output = Vec::with_capacity(parts.len());
        let last_index = parts.len().saturating_sub(1);
        for (index, line) in parts.into_iter().enumerate() {
            if has_trailing_newline && index == last_index && line.is_empty() {
                continue;
            }
            let mut rendered = String::new();
            rendered.push_str(prefix);
            rendered.push_str(line);
            rendered.push('\n');
            output.push(rendered);
        }
        output
    }

    fn flush(&mut self) -> Option<String> {
        if self.pending.is_empty() {
            return None;
        }
        let mut rendered = String::new();
        rendered.push_str(&self.last_prefix);
        rendered.push_str(&self.pending);
        self.pending.clear();
        Some(rendered)
    }
}

fn format_timestamp(log: &TaskLogs) -> Option<String> {
    if log.timestamp_ns != 0 {
        return Some(format!("{:.6}", log.timestamp_ns as f64 / 1_000_000_000.0));
    }
    if log.timestamp != 0.0 {
        return Some(format!("{:.3}", log.timestamp));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{OutputOptions, enable_output_with_writers, output_manager};
    use crate::api::{FileDescriptor, TaskLogs};
    use std::io::{self, Write};
    use std::sync::{Arc, Mutex, OnceLock};

    #[derive(Clone)]
    struct SharedBuffer(Arc<Mutex<Vec<u8>>>);

    impl Write for SharedBuffer {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let mut guard = self.0.lock().expect("buffer lock poisoned");
            guard.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn test_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
            .lock()
            .expect("test lock poisoned")
    }

    #[test]
    fn enable_output_writes_stdout_and_stderr() {
        let _lock = test_lock();
        let stdout = Arc::new(Mutex::new(Vec::new()));
        let stderr = Arc::new(Mutex::new(Vec::new()));
        let _guard = enable_output_with_writers(
            OutputOptions::default(),
            Box::new(SharedBuffer(stdout.clone())),
            Box::new(SharedBuffer(stderr.clone())),
        );

        let manager = output_manager().expect("output manager should be enabled");
        manager.write_task_logs(&[
            TaskLogs {
                data: "hello\n".to_string(),
                file_descriptor: FileDescriptor::Stdout as i32,
                ..Default::default()
            },
            TaskLogs {
                data: "oops\n".to_string(),
                file_descriptor: FileDescriptor::Stderr as i32,
                ..Default::default()
            },
        ]);
        manager.flush();

        let stdout_data = String::from_utf8(stdout.lock().unwrap().clone()).expect("stdout utf8");
        let stderr_data = String::from_utf8(stderr.lock().unwrap().clone()).expect("stderr utf8");
        assert_eq!(stdout_data, "hello\n");
        assert_eq!(stderr_data, "oops\n");
    }

    #[test]
    fn enable_output_prefixes_timestamps() {
        let _lock = test_lock();
        let stdout = Arc::new(Mutex::new(Vec::new()));
        let _guard = enable_output_with_writers(
            OutputOptions {
                show_timestamps: true,
            },
            Box::new(SharedBuffer(stdout.clone())),
            Box::new(SharedBuffer(Arc::new(Mutex::new(Vec::new())))),
        );

        let manager = output_manager().expect("output manager should be enabled");
        manager.write_task_logs(&[TaskLogs {
            data: "log\n".to_string(),
            file_descriptor: FileDescriptor::Stdout as i32,
            timestamp_ns: 1_000_000_000,
            ..Default::default()
        }]);
        manager.flush();

        let stdout_data = String::from_utf8(stdout.lock().unwrap().clone()).expect("stdout utf8");
        assert!(stdout_data.starts_with("[1.000000] "));
        assert!(stdout_data.ends_with("log\n"));
    }
}
