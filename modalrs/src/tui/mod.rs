//! TUI module for modalrs - Modal Rust CLI interactive interface.

mod app;
mod backend;
mod event;
mod ui;

pub use app::{App, AppAction, AppCommand};
pub use event::{Event, EventHandler};

use anyhow::Result;
use ratatui::DefaultTerminal;
use tokio::sync::mpsc;

use backend::Backend;

#[derive(Debug)]
pub enum TuiExit {
    Quit,
    Shell { sandbox_id: String },
}

pub fn run(env: Option<String>) -> Result<TuiExit> {
    let app = App::default();
    let (exit_tx, exit_rx) = std::sync::mpsc::channel();
    ratatui::run(|terminal| run_app(terminal, app, env, exit_tx))
        .map_err(|e| anyhow::anyhow!("TUI error: {}", e))?;
    Ok(exit_rx.try_recv().unwrap_or(TuiExit::Quit))
}

fn run_app(
    terminal: &mut DefaultTerminal,
    mut app: App,
    env: Option<String>,
    exit_tx: std::sync::mpsc::Sender<TuiExit>,
) -> std::io::Result<()> {
    let events = EventHandler::new(250);
    let (backend_tx, mut backend_rx) = mpsc::unbounded_channel();
    let backend = Backend::new(env, backend_tx);

    app.sandboxes_loading = true;
    app.volumes_loading = true;
    app.queue_command(AppCommand::RefreshSandboxes);
    app.queue_command(AppCommand::RefreshVolumes);
    dispatch_commands(&mut app, &backend);

    while app.running {
        while let Ok(event) = backend_rx.try_recv() {
            app.apply_event(event);
        }

        terminal.draw(|frame| ui::render(&app, frame))?;

        match events.next_blocking() {
            Event::Tick => {}
            Event::Key(key_event) => app.handle_key(key_event),
            Event::Resize(width, height) => {
                app.resize(width, height);
            }
        }

        dispatch_commands(&mut app, &backend);
    }

    if let Some(action) = app.take_action() {
        match action {
            AppAction::EnterSandbox { id } => {
                let _ = exit_tx.send(TuiExit::Shell { sandbox_id: id });
            }
        }
    }

    Ok(())
}

fn dispatch_commands(app: &mut App, backend: &Backend) {
    for command in app.take_commands() {
        match command {
            AppCommand::RefreshSandboxes => backend.refresh_sandboxes(),
            AppCommand::RefreshVolumes => backend.refresh_volumes(),
            AppCommand::TerminateSandbox { id, name } => {
                backend.terminate_sandbox(id, name);
            }
            AppCommand::DeleteVolume { name } => backend.delete_volume(name),
            AppCommand::DownloadVolume {
                name,
                remote_path,
                local_destination,
            } => backend.download_volume(name, remote_path, local_destination),
            AppCommand::ListVolumeFiles { volume_id, path } => {
                backend.list_volume_files(volume_id, path);
            }
            AppCommand::FetchVolumeFile { volume_id, path } => {
                backend.fetch_volume_file(volume_id, path);
            }
            AppCommand::CopyVolumeFile { volume_id, path } => {
                backend.copy_volume_file(volume_id, path);
            }
            AppCommand::DownloadVolumeFile {
                volume_id,
                path,
                local_destination,
            } => {
                backend.download_volume_file_by_id(volume_id, path, local_destination);
            }
            AppCommand::DownloadVolumeDirectory {
                volume_id,
                path,
                local_destination,
            } => {
                backend.download_volume_directory_by_id(volume_id, path, local_destination);
            }
            AppCommand::RefreshTunnels { sandbox_id } => {
                backend.refresh_tunnels(sandbox_id);
            }
            AppCommand::CopyText { text } => {
                backend.copy_text(text);
            }
            AppCommand::TerminateAllSandboxes => backend.terminate_all_sandboxes(),
            AppCommand::DeleteAllVolumes => backend.delete_all_volumes(),
        }
    }
}
