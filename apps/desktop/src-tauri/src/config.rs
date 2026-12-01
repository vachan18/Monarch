//! Runtime configuration read from environment variables.
//!
//! DevPulse reads these from the process environment only; it does not load `.env` files.
//! The documented variables are listed in `.env.example` at the repository root.

use std::path::PathBuf;

use thiserror::Error;

/// Overrides the directory holding the database and other local data.
pub const DATA_DIR_VAR: &str = "DEVPULSE_DATA_DIR";
/// `tracing` filter directive, for example `debug` or `info,devpulse_storage=debug`.
pub const LOG_VAR: &str = "DEVPULSE_LOG";
/// Preferred loopback port of the local event service.
pub const PORT_VAR: &str = "DEVPULSE_PORT";

const DEFAULT_LOG_FILTER: &str = "info,sqlx=warn";
const DATABASE_FILE_NAME: &str = "devpulse.db";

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
    /// `default_data_dir` is used when `DEVPULSE_DATA_DIR` is unset; normally the per-user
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
            .join(devpulse_engine::service_file::SERVICE_FILE_NAME)
    }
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
