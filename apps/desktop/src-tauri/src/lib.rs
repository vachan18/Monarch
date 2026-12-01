mod actions;
mod commands;
mod config;
mod placement;
mod settings;
mod tray;
mod windows;

use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::Arc;

use devpulse_storage::{Database, StorageError};
use tauri::async_runtime::JoinHandle;
use tauri::{App, AppHandle, Manager, RunEvent};
use tracing_subscriber::EnvFilter;

use crate::config::{AppConfig, ConfigError};
use crate::settings::SettingsStore;

/// Passed by the Windows startup entry so DevPulse starts in the tray without opening the
/// dashboard. Registered through `tauri-plugin-autostart`.
const AUTOSTART_ARG: &str = "--autostart";

#[derive(Debug, thiserror::Error)]
enum StartupError {
    #[error("could not resolve the application data directory: {0}")]
    AppDataDir(#[source] tauri::Error),
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error("could not create the data directory {}: {source}", path.display())]
    CreateDataDir {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error("could not create the windows or tray icon: {0}")]
    Shell(#[from] tauri::Error),
}

/// Background task that persists settings; aborted at shutdown before the final flush.
struct SettingsWriter(JoinHandle<()>);

/// Builds and runs the Tauri application.
///
/// # Panics
///
/// Panics if the Tauri runtime fails to start or startup (configuration, data directory,
/// database, windows) fails. The cause is logged before the panic.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        // Must be the first plugin: a second launch hands over to the running instance and
        // exits before anything else (database, tray) is initialized.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if !launched_by_autostart(&args) {
                windows::show_dashboard(app);
            }
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg(AUTOSTART_ARG)
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::set_widget_visible,
            commands::set_widget_expanded,
            commands::set_widget_always_on_top,
            commands::set_notifications_enabled,
            commands::set_launch_on_startup,
            commands::show_dashboard,
        ])
        .on_window_event(windows::handle_window_event)
        .setup(|app| {
            setup(app).map_err(|error| {
                tracing::error!(%error, "startup failed");
                error.into()
            })
        })
        .build(tauri::generate_context!())
        .expect("error while starting DevPulse AI");

    app.run(|handle, event| match event {
        // The last window closing must not stop the app: DevPulse keeps monitoring from the
        // tray. Explicit exits (`app.exit`, tray "Exit") carry a code and are allowed.
        RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        RunEvent::Exit => shutdown(handle),
        _ => {}
    });
}

fn launched_by_autostart<I>(args: I) -> bool
where
    I: IntoIterator,
    I::Item: AsRef<OsStr>,
{
    args.into_iter()
        .any(|arg| arg.as_ref() == OsStr::new(AUTOSTART_ARG))
}

/// Persists pending settings and closes the database (checkpointing the WAL).
fn shutdown(handle: &AppHandle) {
    tracing::info!("shutting down");
    if let Some(writer) = handle.try_state::<SettingsWriter>() {
        writer.0.abort();
    }
    if let Some(store) = handle.try_state::<Arc<SettingsStore>>()
        && let Err(error) = tauri::async_runtime::block_on(store.flush())
    {
        tracing::warn!(%error, "could not save desktop settings on exit");
    }
    if let Some(database) = handle.try_state::<Database>() {
        tauri::async_runtime::block_on(database.close());
    }
}

fn setup(app: &mut App) -> Result<(), StartupError> {
    let default_data_dir = app
        .path()
        .app_data_dir()
        .map_err(StartupError::AppDataDir)?;
    let config = AppConfig::from_env(default_data_dir)?;
    init_logging(&config.log_filter);

    std::fs::create_dir_all(&config.data_dir).map_err(|source| StartupError::CreateDataDir {
        path: config.data_dir.clone(),
        source,
    })?;

    let database_path = config.database_path();
    let database = tauri::async_runtime::block_on(Database::open(&database_path))?;
    tracing::info!(path = %database_path.display(), "database ready");

    let store = Arc::new(tauri::async_runtime::block_on(SettingsStore::load(
        database.clone(),
    )));
    let writer = tauri::async_runtime::spawn({
        let store = Arc::clone(&store);
        async move { store.run_writer().await }
    });
    app.manage(database);
    app.manage(SettingsWriter(writer));
    app.manage(Arc::clone(&store));

    let handle = app.handle();
    let autostarted = launched_by_autostart(std::env::args_os());
    windows::create_dashboard(handle, !autostarted)?;
    windows::create_widget(handle, &store.snapshot())?;
    tray::create(handle, &actions::settings_view(handle))?;
    tracing::info!(autostarted, "desktop shell ready");
    Ok(())
}

/// Logs to stderr. Release builds on Windows have no console, so persistent log files are
/// added together with diagnostics in a later phase.
fn init_logging(filter: &str) {
    let (env_filter, invalid_filter) = match EnvFilter::try_new(filter) {
        Ok(env_filter) => (env_filter, None),
        Err(error) => (EnvFilter::new("info"), Some(error)),
    };
    // `try_init` fails only if a subscriber is already installed, which is harmless.
    let _ = tracing_subscriber::fmt()
        .with_env_filter(env_filter)
        .try_init();
    if let Some(error) = invalid_filter {
        tracing::warn!(%error, "invalid {} value; falling back to `info`", config::LOG_VAR);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_the_autostart_argument() {
        assert!(launched_by_autostart(["devpulse.exe", AUTOSTART_ARG]));
        assert!(!launched_by_autostart(["devpulse.exe"]));
        assert!(!launched_by_autostart([
            "devpulse.exe",
            "--autostart=false"
        ]));
        assert!(!launched_by_autostart(std::iter::empty::<&str>()));
    }
}
