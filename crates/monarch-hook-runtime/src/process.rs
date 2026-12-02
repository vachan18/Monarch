//! Helpers for the short-lived hook process.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::DATA_DIR_ARG;

/// The value following [`DATA_DIR_ARG`], if present and absolute.
pub fn data_dir_arg(args: impl IntoIterator<Item = OsString>) -> Option<PathBuf> {
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == DATA_DIR_ARG {
            let dir = PathBuf::from(args.next()?);
            return dir.is_absolute().then_some(dir);
        }
    }
    None
}

/// The current time in Unix epoch milliseconds.
#[must_use]
pub fn now_ms() -> i64 {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
}

/// 128 random bits as hex. Falls back to time and process id if the OS RNG fails, which only
/// risks a duplicate id, never a crash.
#[must_use]
pub fn random_id() -> String {
    let mut bytes = [0_u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        bytes = (nanos ^ (u128::from(std::process::id()) << 96)).to_le_bytes();
    }
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_data_dir_argument() {
        let absolute = std::env::temp_dir();
        let args = |values: &[&std::ffi::OsStr]| {
            values.iter().map(|v| v.to_os_string()).collect::<Vec<_>>()
        };
        assert_eq!(
            data_dir_arg(args(&["--data-dir".as_ref(), absolute.as_os_str()])),
            Some(absolute.clone())
        );
        assert_eq!(
            data_dir_arg(args(&["--data-dir".as_ref(), "relative".as_ref()])),
            None
        );
        assert_eq!(data_dir_arg(args(&["--data-dir".as_ref()])), None);
        assert_eq!(data_dir_arg(args(&[])), None);
    }

    #[test]
    fn random_ids_are_unique_hex() {
        let a = random_id();
        assert_eq!(a.len(), 32);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, random_id());
    }
}
