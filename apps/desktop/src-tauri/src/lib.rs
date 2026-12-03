mod actions;
mod commands;
mod config;
mod connectors;
mod insights;
mod notifications;
mod placement;
mod settings;
mod tray;
mod windows;

use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use monarch_engine::{EngineConfig, EngineError, EventEngine, TokenError, service_file};
use monarch_storage::{Database, StorageError};
use tauri::async_runtime::JoinHandle;
use tauri::{App, AppHandle, Manager, RunEvent};
use tracing_subscriber::EnvFilter;

use crate::commands::EventServiceEndpoint;
use crate::config::{AppConfig, ConfigError};
use crate::connectors::{AntigravityConnector, ClaudeCodeConnector, Connectors};
use crate::insights::Intelligence;
use crate::notifications::NotificationService;
use crate::settings::SettingsStore;

/// Passed by the Windows startup entry so Monarch starts in the tray without opening the
/// dashboard. Registered through `tauri-plugin-autostart`.
const AUTOSTART_ARG: &str = "--autostart";

#[derive(Debug, thiserror::Error)]
enum StartupError {
    #[error("could not resolve the application data directory: {0}")]
    AppDataDir(#[source] tauri::Error),
    #[error(transparent)]
    Config(#[from] ConfigError),
    /// Fatal so that a failed move never leaves the old data behind an empty new database.
    #[error(
        "could not move data from the previous app name (DevPulse AI); close any running copy and start again: {0}"
    )]
    LegacyData(#[source] std::io::Error),
    #[error("could not create the data directory {}: {source}", path.display())]
    CreateDataDir {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error("could not create the event service token: {0}")]
    Token(#[from] TokenError),
    #[error("could not start the event service: {0}")]
    Engine(#[from] EngineError),
    #[error("could not write the event service file {}: {source}", path.display())]
    ServiceFile {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("could not create the windows or tray icon: {0}")]
    Shell(#[from] tauri::Error),
}

/// Background task that persists settings; aborted at shutdown before the final flush.
struct SettingsWriter(JoinHandle<()>);

/// The running event engine; taken out and stopped at shutdown, before the database closes.
struct EngineState(Mutex<Option<EventEngine>>);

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
            commands::get_claude_code_status,
            commands::set_claude_code_enabled,
            commands::get_antigravity_status,
            commands::set_antigravity_enabled,
            commands::add_antigravity_workspace,
            commands::remove_antigravity_workspace,
            commands::set_notification_preferences,
            commands::get_notification_history,
            commands::set_notification_read,
            commands::mark_all_notifications_read,
            commands::dismiss_notification,
            commands::clear_notifications,
            commands::get_notification_system_status,
            commands::list_voices,
            commands::test_announcement,
            commands::get_voice_service_status,
            commands::set_elevenlabs_api_key,
            commands::remove_elevenlabs_api_key,
            commands::set_insight_preferences,
            commands::get_ai_status,
            commands::set_ai_api_key,
            commands::remove_ai_api_key,
            commands::get_analytics,
            commands::get_summary,
            commands::clear_ai_cache,
            commands::get_event_service,
        ])
        .on_window_event(windows::handle_window_event)
        .setup(|app| {
            setup(app).map_err(|error| {
                tracing::error!(%error, "startup failed");
                error.into()
            })
        })
        .build(tauri::generate_context!())
        .expect("error while starting Monarch");

    app.run(|handle, event| match event {
        // The last window closing must not stop the app: Monarch keeps monitoring from the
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

/// Stops the event engine, persists pending settings and closes the database (checkpointing
/// the WAL).
fn shutdown(handle: &AppHandle) {
    tracing::info!("shutting down");
    if let Some(service) = handle.try_state::<NotificationService>() {
        service.stop();
    }
    if let Some(intelligence) = handle.try_state::<Intelligence>() {
        intelligence.stop();
    }
    let engine = handle.try_state::<EngineState>().and_then(|state| {
        state
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    });
    if let Some(engine) = engine {
        tauri::async_runtime::block_on(engine.shutdown());
    }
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
    let config = AppConfig::from_env(default_data_dir.clone())?;
    init_logging(&config.log_filter);

    config
        .migrate_legacy_data(&default_data_dir)
        .map_err(StartupError::LegacyData)?;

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
    let (engine, endpoint) = start_event_engine(&config, database.clone())?;
    let (claude_code, antigravity) = match app.path().home_dir() {
        Ok(home_dir) => (
            Some(Arc::new(ClaudeCodeConnector::new(
                &config.data_dir,
                &home_dir,
            ))),
            Some(Arc::new(AntigravityConnector::new(
                &config.data_dir,
                &home_dir,
            ))),
        ),
        Err(error) => {
            tracing::warn!(%error, "home directory not found; agent integrations are unavailable");
            (None, None)
        }
    };
    if let Some(connector) = &claude_code {
        connector.deliver_buffered_events(engine.handle().clone());
    }
    if let Some(connector) = &antigravity {
        connector.deliver_buffered_events(engine.handle().clone());
    }
    let intelligence = Intelligence::start(app.handle(), database.clone(), Arc::clone(&store));
    let notifier = NotificationService::start(
        app.handle(),
        engine.handle(),
        database.clone(),
        Arc::clone(&store),
        &config.data_dir,
        intelligence.context_sender(),
    );
    app.manage(notifier);
    app.manage(intelligence);
    app.manage(Connectors {
        claude_code,
        antigravity,
    });
    app.manage(EngineState(Mutex::new(Some(engine))));
    app.manage(endpoint);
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

/// Starts the local event service and publishes its port and token for agent adapters. The
/// returned endpoint lets the UI windows open the live activity stream.
fn start_event_engine(
    config: &AppConfig,
    database: Database,
) -> Result<(EventEngine, EventServiceEndpoint), StartupError> {
    let service_file = config.service_file_path();
    let token = service_file::load_or_generate_token(&service_file)?;
    let mut engine_config = EngineConfig::default();
    if let Some(port) = config.event_port {
        engine_config.port = port;
    }
    let engine =
        tauri::async_runtime::block_on(EventEngine::start(database, token.clone(), engine_config))?;
    let port = engine.local_addr().port();
    if let Err(source) = service_file::write_service_file(&service_file, port, &token) {
        tauri::async_runtime::block_on(engine.shutdown());
        return Err(StartupError::ServiceFile {
            path: service_file,
            source,
        });
    }
    Ok((engine, EventServiceEndpoint { port, token }))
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
        assert!(launched_by_autostart(["monarch.exe", AUTOSTART_ARG]));
        assert!(!launched_by_autostart(["monarch.exe"]));
        assert!(!launched_by_autostart(["monarch.exe", "--autostart=false"]));
        assert!(!launched_by_autostart(std::iter::empty::<&str>()));
    }
}
