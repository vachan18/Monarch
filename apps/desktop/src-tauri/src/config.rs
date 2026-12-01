//! Runtime configuration read from environment variables.
//!
//! Monarch reads these from the process environment only; it does not load `.env` files.
//! The documented variables are listed in `.env.example` at the repository root.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use thiserror::Error;

/// Overrides the directory holding the database and other local data.
pub const DATA_DIR_VAR: &str = "MONARCH_DATA_DIR";
/// `tracing` filter directive, for example `debug` or `info,monarch_storage=debug`.
pub const LOG_VAR: &str = "MONARCH_LOG";
/// Preferred loopback port of the local event service.
pub const PORT_VAR: &str = "MONARCH_PORT";

const DEFAULT_LOG_FILTER: &str = "info,sqlx=warn";
const DATABASE_FILE_NAME: &str = "monarch.db";

/// Data directory name (the Tauri identifier) used before the product was renamed from
/// DevPulse AI to Monarch.
const LEGACY_APP_DIR_NAME: &str = "com.devpulseai.desktop";
/// Database file name used before the rename.
const LEGACY_DATABASE_FILE_NAME: &str = "devpulse.db";
/// SQLite companion files that must move with the database. The main file goes last, so an
/// interrupted migration is retried on the next start instead of leaving WAL data behind.
const SQLITE_FILE_SUFFIXES: [&str; 3] = ["-wal", "-shm", ""];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppConfig {
    pub data_dir: PathBuf,
    pub log_filter: String,
    /// Preferred event service port; `None` uses the engine default.
    pub event_port: Option<u16>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("{DATA_DIR_VAR} must be an absolute path, got `{}`", .0.display())]
    RelativeDataDir(PathBuf),
    #[error("{PORT_VAR} must be a port number between 1 and 65535, got `{0}`")]
    InvalidPort(String),
}

impl AppConfig {
    /// Builds the configuration from the process environment.
    ///
    /// `default_data_dir` is used when `MONARCH_DATA_DIR` is unset; normally the per-user
    /// application data directory resolved by Tauri.
    pub fn from_env(default_data_dir: PathBuf) -> Result<Self, ConfigError> {
        Self::from_lookup(|key| std::env::var(key).ok(), default_data_dir)
    }

    fn from_lookup(
        lookup: impl Fn(&str) -> Option<String>,
        default_data_dir: PathBuf,
    ) -> Result<Self, ConfigError> {
        let non_blank = |key: &str| lookup(key).filter(|value| !value.trim().is_empty());

        let data_dir = match non_blank(DATA_DIR_VAR) {
            Some(value) => {
                let path = PathBuf::from(value);
                if !path.is_absolute() {
                    return Err(ConfigError::RelativeDataDir(path));
                }
                path
            }
            None => default_data_dir,
        };
        let log_filter = non_blank(LOG_VAR).unwrap_or_else(|| DEFAULT_LOG_FILTER.to_owned());
        let event_port = match non_blank(PORT_VAR) {
            Some(value) => match value.trim().parse::<u16>() {
                Ok(port) if port != 0 => Some(port),
                _ => return Err(ConfigError::InvalidPort(value)),
            },
            None => None,
        };

        Ok(Self {
            data_dir,
            log_filter,
            event_port,
        })
    }

    pub fn database_path(&self) -> PathBuf {
        self.data_dir.join(DATABASE_FILE_NAME)
    }

    /// Where adapters read the event service port and token from.
    pub fn service_file_path(&self) -> PathBuf {
        self.data_dir
            .join(monarch_engine::service_file::SERVICE_FILE_NAME)
    }

    /// Carries local data over from the pre-rename (DevPulse AI) locations. Idempotent.
    ///
    /// When the default data directory is in use and does not exist yet, the old per-user
    /// directory is moved there. Then, if no Monarch database exists, the old database file is
    /// renamed together with its WAL and shared-memory files. Existing Monarch data is never
    /// overwritten.
    pub fn migrate_legacy_data(&self, default_data_dir: &Path) -> std::io::Result<()> {
        if self.data_dir == default_data_dir
            && !self.data_dir.exists()
            && let Some(legacy_dir) = default_data_dir
                .parent()
                .map(|parent| parent.join(LEGACY_APP_DIR_NAME))
            && legacy_dir.is_dir()
        {
            std::fs::rename(&legacy_dir, &self.data_dir)?;
            tracing::info!(
                from = %legacy_dir.display(),
                to = %self.data_dir.display(),
                "moved the data directory from the previous app name"
            );
        }

        let database = self.database_path();
        let legacy_database = self.data_dir.join(LEGACY_DATABASE_FILE_NAME);
        if !database.exists() && legacy_database.is_file() {
            for suffix in SQLITE_FILE_SUFFIXES {
                let from = with_suffix(&legacy_database, suffix);
                if from.exists() {
                    std::fs::rename(&from, with_suffix(&database, suffix))?;
                }
            }
            tracing::info!(path = %database.display(), "renamed the database from the previous app name");
        }
        Ok(())
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path.as_os_str());
    name.push(suffix);
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn absolute(path: &str) -> PathBuf {
        // An absolute path on the host OS so the tests also pass on Linux CI.
        std::env::temp_dir().join(path)
    }

    fn config_with(vars: &[(&str, &str)]) -> Result<AppConfig, ConfigError> {
        let vars: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        AppConfig::from_lookup(|key| vars.get(key).cloned(), absolute("default"))
    }

    #[test]
    fn uses_defaults_when_unset() {
        let config = config_with(&[]).expect("valid config");
        assert_eq!(config.data_dir, absolute("default"));
        assert_eq!(config.log_filter, DEFAULT_LOG_FILTER);
        assert_eq!(config.event_port, None);
        assert_eq!(
            config.database_path(),
            absolute("default").join(DATABASE_FILE_NAME)
        );
    }

    #[test]
    fn blank_values_fall_back_to_defaults() {
        let config = config_with(&[(DATA_DIR_VAR, "  "), (LOG_VAR, "")]).expect("valid config");
        assert_eq!(config.data_dir, absolute("default"));
        assert_eq!(config.log_filter, DEFAULT_LOG_FILTER);
    }

    #[test]
    fn honours_overrides() {
        let custom = absolute("custom");
        let custom_str = custom.to_str().expect("utf-8 temp dir");
        let config = config_with(&[
            (DATA_DIR_VAR, custom_str),
            (LOG_VAR, "debug"),
            (PORT_VAR, " 50123 "),
        ])
        .expect("valid config");
        assert_eq!(config.data_dir, custom);
        assert_eq!(config.log_filter, "debug");
        assert_eq!(config.event_port, Some(50123));
    }

    #[test]
    fn rejects_relative_data_dir() {
        assert_eq!(
            config_with(&[(DATA_DIR_VAR, "relative/dir")]),
            Err(ConfigError::RelativeDataDir(PathBuf::from("relative/dir")))
        );
    }

    fn config_at(data_dir: &Path) -> AppConfig {
        AppConfig {
            data_dir: data_dir.to_path_buf(),
            log_filter: DEFAULT_LOG_FILTER.to_owned(),
            event_port: None,
        }
    }

    fn write(path: &Path, contents: &str) {
        std::fs::create_dir_all(path.parent().expect("parent")).expect("create dir");
        std::fs::write(path, contents).expect("write file");
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).expect("read file")
    }

    #[test]
    fn moves_the_legacy_data_directory_and_database() {
        let root = tempfile::tempdir().expect("temp dir");
        let legacy = root.path().join(LEGACY_APP_DIR_NAME);
        write(&legacy.join(LEGACY_DATABASE_FILE_NAME), "db");
        write(&legacy.join("devpulse.db-wal"), "wal");
        write(&legacy.join("event-service.json"), "service");
        let default_dir = root.path().join("com.monarch.desktop");
        let config = config_at(&default_dir);

        config.migrate_legacy_data(&default_dir).expect("migrate");

        assert!(!legacy.exists());
        assert_eq!(read(&config.database_path()), "db");
        assert_eq!(read(&default_dir.join("monarch.db-wal")), "wal");
        assert_eq!(read(&default_dir.join("event-service.json")), "service");
        assert!(!default_dir.join(LEGACY_DATABASE_FILE_NAME).exists());

        // Running again is a no-op.
        config
            .migrate_legacy_data(&default_dir)
            .expect("migrate again");
        assert_eq!(read(&config.database_path()), "db");
    }

    #[test]
    fn never_overwrites_existing_monarch_data() {
        let root = tempfile::tempdir().expect("temp dir");
        let legacy = root.path().join(LEGACY_APP_DIR_NAME);
        write(&legacy.join(LEGACY_DATABASE_FILE_NAME), "old");
        let default_dir = root.path().join("com.monarch.desktop");
        write(&default_dir.join(DATABASE_FILE_NAME), "new");
        write(&default_dir.join(LEGACY_DATABASE_FILE_NAME), "stray");
        let config = config_at(&default_dir);

        config.migrate_legacy_data(&default_dir).expect("migrate");

        assert_eq!(read(&config.database_path()), "new");
        assert_eq!(read(&legacy.join(LEGACY_DATABASE_FILE_NAME)), "old");
        assert_eq!(read(&default_dir.join(LEGACY_DATABASE_FILE_NAME)), "stray");
    }

    #[test]
    fn custom_data_dir_renames_only_its_own_database() {
        let root = tempfile::tempdir().expect("temp dir");
        let legacy = root.path().join(LEGACY_APP_DIR_NAME);
        write(&legacy.join(LEGACY_DATABASE_FILE_NAME), "default");
        let custom = root.path().join("custom");
        write(&custom.join(LEGACY_DATABASE_FILE_NAME), "custom");
        let config = config_at(&custom);

        config
            .migrate_legacy_data(&root.path().join("com.monarch.desktop"))
            .expect("migrate");

        assert_eq!(read(&config.database_path()), "custom");
        assert!(legacy.join(LEGACY_DATABASE_FILE_NAME).exists());
    }

    #[test]
    fn without_legacy_data_nothing_changes() {
        let root = tempfile::tempdir().expect("temp dir");
        let default_dir = root.path().join("com.monarch.desktop");
        config_at(&default_dir)
            .migrate_legacy_data(&default_dir)
            .expect("migrate");
        assert!(!default_dir.exists());
    }

    #[test]
    fn rejects_invalid_ports() {
        for value in ["0", "65536", "-1", "http"] {
            assert_eq!(
                config_with(&[(PORT_VAR, value)]),
                Err(ConfigError::InvalidPort(value.to_owned())),
                "{value}"
            );
        }
    }
}
