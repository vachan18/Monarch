//! A connector's local delivery state: buffered events and the last delivery failure.
//!
//! The hook process records a failure when it cannot deliver an event and clears it on its
//! next success; the desktop app reads both for connector diagnostics.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::spool::Spool;

const LAST_ERROR_FILE: &str = "last-error.json";
/// Longest error message kept.
pub const MAX_ERROR_CHARS: usize = 200;

/// The most recent delivery failure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastError {
    pub at_ms: i64,
    pub message: String,
}

/// Records a delivery failure in the connector directory. Best effort.
pub fn record_error(dir: &Path, at_ms: i64, message: &str) {
    let error = LastError {
        at_ms,
        message: message.chars().take(MAX_ERROR_CHARS).collect(),
    };
    let Ok(contents) = serde_json::to_vec(&error) else {
        return;
    };
    let _ = fs::create_dir_all(dir);
    // Write-then-rename so a reader never sees a partial file. The name is unique per process
    // because hooks run concurrently.
    let temp = dir.join(format!("{LAST_ERROR_FILE}.{}.tmp", std::process::id()));
    if fs::write(&temp, contents).is_ok() && fs::rename(&temp, dir.join(LAST_ERROR_FILE)).is_err() {
        let _ = fs::remove_file(&temp);
    }
}

/// Clears the recorded failure after a successful delivery. Best effort.
pub fn clear_error(dir: &Path) {
    let path = dir.join(LAST_ERROR_FILE);
    if path.exists() {
        let _ = fs::remove_file(path);
    }
}

/// The recorded failure, if any.
#[must_use]
pub fn read_error(dir: &Path) -> Option<LastError> {
    let bytes = fs::read(dir.join(LAST_ERROR_FILE)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Buffered events and the last error of the connector directory `dir`.
#[must_use]
pub fn read_local_state(dir: &Path) -> (usize, Option<LastError>) {
    let buffered = Spool::new(dir).len().unwrap_or(0);
    (buffered, read_error(dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_are_recorded_and_cleared() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert_eq!(read_error(dir.path()), None);
        record_error(dir.path(), 5, &"x".repeat(500));
        let error = read_error(dir.path()).expect("error");
        assert_eq!(error.at_ms, 5);
        assert_eq!(error.message.len(), MAX_ERROR_CHARS);
        assert_eq!(read_local_state(dir.path()), (0, Some(error)));
        clear_error(dir.path());
        assert_eq!(read_error(dir.path()), None);
    }
}
