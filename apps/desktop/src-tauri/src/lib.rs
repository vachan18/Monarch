mod config;

use std::path::PathBuf;

use devpulse_storage::{Database, StorageError};
use tauri::{App, Manager, RunEvent};
use tracing_subscriber::EnvFilter;

use crate::config::{AppConfig, ConfigError};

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
}

/// Builds and runs the Tauri application.
///
/// # Panics
///
/// Panics if the Tauri runtime fails to start or startup (configuration, data directory,
/// database) fails. The cause is logged before the panic.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .setup(|app| {
            setup(app).map_err(|error| {
                tracing::error!(%error, "startup failed");
                error.into()
            })
        })
        .build(tauri::generate_context!())
        .expect("error while starting DevPulse AI");

    app.run(|handle, event| {
        if let RunEvent::Exit = event
            && let Some(database) = handle.try_state::<Database>()
        {
            tauri::async_runtime::block_on(database.close());
        }
    });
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

    app.manage(database);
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
