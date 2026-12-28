//! Diagnostic logging to the console and to a small log file.
//!
//! Release builds on Windows have no console, so the file is the only place where problems on a
//! user's PC can be seen.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, fmt as log_format};

use crate::config;

const FILE_NAME: &str = "monarch.log";
const PREVIOUS_FILE_NAME: &str = "monarch.old.log";
/// The log never takes more than about twice this: the current file and the previous one.
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

/// Logs to the console and, if `dir` is given and writable, to the log file in it.
pub fn init(filter: &str, dir: Option<&Path>) {
    let (env_filter, invalid_filter) = match EnvFilter::try_new(filter) {
        Ok(env_filter) => (env_filter, None),
        Err(error) => (EnvFilter::new("info"), Some(error)),
    };
    let (file, file_error) = match dir.map(|dir| LogFile::open(dir, MAX_FILE_BYTES)) {
        Some(Ok(file)) => (Some(file), None),
        Some(Err(error)) => (None, Some(error)),
        None => (None, None),
    };
    let file_layer = file.map(|file| {
        log_format::layer()
            .with_ansi(false)
            .with_writer(Mutex::new(file))
    });
    // `try_init` fails only if a subscriber is already installed, which is harmless.
    let _ = tracing_subscriber::registry()
        .with(env_filter)
        .with(log_format::layer())
        .with(file_layer)
        .try_init();
    if let Some(error) = invalid_filter {
        tracing::warn!(%error, "invalid {} value; falling back to `info`", config::LOG_VAR);
    }
    if let Some(error) = file_error {
        tracing::warn!(%error, "could not open the log file");
    }

    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        tracing::error!(%panic, "Monarch crashed");
        default_hook(panic);
    }));
}

/// An append-only log file that is moved to [`PREVIOUS_FILE_NAME`] when it is full.
struct LogFile {
    dir: PathBuf,
    max_bytes: u64,
    file: File,
    size: u64,
}

impl LogFile {
    fn open(dir: &Path, max_bytes: u64) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(FILE_NAME))?;
        let size = file.metadata()?.len();
        Ok(Self {
            dir: dir.to_owned(),
            max_bytes,
            file,
            size,
        })
    }
}

impl Write for LogFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.size > 0 && self.size + buf.len() as u64 > self.max_bytes {
            // If the file cannot be moved (another program has it open), keep appending to it
            // and try again on the next write: a large log is better than a missing one.
            let _ = fs::rename(self.dir.join(FILE_NAME), self.dir.join(PREVIOUS_FILE_NAME));
            *self = Self::open(&self.dir, self.max_bytes)?;
        }
        let written = self.file.write(buf)?;
        self.size += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(dir: &Path, name: &str) -> String {
        fs::read_to_string(dir.join(name)).unwrap_or_default()
    }

    #[test]
    fn keeps_entries_from_earlier_runs() {
        let temp = tempfile::tempdir().expect("temp dir");
        let dir = temp.path().join("logs");
        for line in ["first run\n", "second run\n"] {
            let mut log = LogFile::open(&dir, 1024).expect("open");
            log.write_all(line.as_bytes()).expect("write");
        }
        assert_eq!(read(&dir, FILE_NAME), "first run\nsecond run\n");
    }

    #[test]
    fn a_full_file_is_replaced_and_only_one_previous_file_is_kept() {
        let temp = tempfile::tempdir().expect("temp dir");
        let mut log = LogFile::open(temp.path(), 10).expect("open");
        for line in ["11111111\n", "22222222\n", "33333333\n"] {
            log.write_all(line.as_bytes()).expect("write");
        }
        assert_eq!(read(temp.path(), FILE_NAME), "33333333\n");
        assert_eq!(read(temp.path(), PREVIOUS_FILE_NAME), "22222222\n");
        assert_eq!(fs::read_dir(temp.path()).expect("list").count(), 2);
    }
}
