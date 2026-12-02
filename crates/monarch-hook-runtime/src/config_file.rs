//! Safe editing of an agent's JSON configuration file (Claude Code `settings.json`,
//! Antigravity `hooks.json`).
//!
//! - A file that is not valid JSON, or is unexpectedly large, is never rewritten.
//! - Before a change, the previous file is copied to `<file>.monarch-backup`.
//! - New content is written to `<file>.monarch-tmp` and renamed over the original, so the agent
//!   never reads a partial file.
//! - Key order is preserved (`serde_json` is built with `preserve_order`), and a UTF-8 byte
//!   order mark is accepted.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

/// Largest config file read.
pub const MAX_CONFIG_BYTES: u64 = 4 * 1024 * 1024;
pub const BACKUP_SUFFIX: &str = "monarch-backup";
pub const TEMP_SUFFIX: &str = "monarch-tmp";

#[derive(Debug, thiserror::Error)]
pub enum ConfigFileError {
    #[error("could not access {}: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{} is not valid JSON ({source}); fix or remove it, then try again", path.display())]
    InvalidJson {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("{} is larger than expected; it was not changed", .0.display())]
    TooLarge(PathBuf),
}

/// The file's original bytes and parsed content, or `None` if it does not exist. An empty
/// (or whitespace-only) file counts as `{}`.
///
/// # Errors
///
/// See [`ConfigFileError`].
pub fn read_json(path: &Path) -> Result<Option<(Vec<u8>, Value)>, ConfigFileError> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(ConfigFileError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let mut bytes = Vec::new();
    file.take(MAX_CONFIG_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|source| ConfigFileError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    if bytes.len() as u64 > MAX_CONFIG_BYTES {
        return Err(ConfigFileError::TooLarge(path.to_path_buf()));
    }
    let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let value = if text.iter().all(u8::is_ascii_whitespace) {
        Value::Object(Map::new())
    } else {
        serde_json::from_slice(text).map_err(|source| ConfigFileError::InvalidJson {
            path: path.to_path_buf(),
            source,
        })?
    };
    Ok(Some((bytes, value)))
}

/// Writes `root` as pretty JSON, backing up `original` (the bytes read before the change)
/// first when the file existed.
///
/// # Errors
///
/// [`ConfigFileError::Io`] if a directory or file cannot be written. The original file is left
/// in place when the final rename fails.
pub fn write_json(
    path: &Path,
    original: Option<&[u8]>,
    root: &Value,
) -> Result<(), ConfigFileError> {
    let io_error = |source| ConfigFileError::Io {
        path: path.to_path_buf(),
        source,
    };
    let mut contents =
        serde_json::to_string_pretty(root).map_err(|source| ConfigFileError::InvalidJson {
            path: path.to_path_buf(),
            source,
        })?;
    contents.push('\n');

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(io_error)?;
    }
    if let Some(original) = original {
        fs::write(sibling(path, BACKUP_SUFFIX), original).map_err(io_error)?;
    }
    let temp = sibling(path, TEMP_SUFFIX);
    fs::write(&temp, contents).map_err(io_error)?;
    fs::rename(&temp, path).map_err(|source| {
        let _ = fs::remove_file(&temp);
        io_error(source)
    })
}

/// `hooks.json` → `hooks.json.<suffix>`.
#[must_use]
pub fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(suffix);
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_missing_empty_bom_and_invalid_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("config.json");
        assert!(read_json(&path).expect("missing").is_none());

        fs::write(&path, "  \n").expect("write");
        assert_eq!(
            read_json(&path).expect("empty").expect("exists").1,
            json!({})
        );

        fs::write(&path, "\u{feff}{\"a\":1}").expect("write");
        assert_eq!(
            read_json(&path).expect("bom").expect("exists").1,
            json!({"a": 1})
        );

        fs::write(&path, "{ \"a\": ").expect("write");
        assert!(matches!(
            read_json(&path),
            Err(ConfigFileError::InvalidJson { .. })
        ));
    }

    #[test]
    fn writes_with_a_backup_and_no_leftover_temp_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("nested").join("config.json");
        write_json(&path, None, &json!({"b": 1, "a": 2})).expect("create");
        assert!(!sibling(&path, BACKUP_SUFFIX).exists());

        let (original, _) = read_json(&path).expect("read").expect("exists");
        write_json(&path, Some(&original), &json!({"c": 3})).expect("rewrite");
        assert_eq!(
            fs::read(sibling(&path, BACKUP_SUFFIX)).expect("backup"),
            original
        );
        assert!(!sibling(&path, TEMP_SUFFIX).exists());
        // Key order survives a round trip.
        assert_eq!(
            String::from_utf8(original).expect("utf-8"),
            "{\n  \"b\": 1,\n  \"a\": 2\n}\n"
        );
    }
}
