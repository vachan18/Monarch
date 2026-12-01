//! The service file tells local agent adapters where the event service listens and which token
//! to send.
//!
//! It lives in the per-user application data directory, which on Windows is only accessible to
//! the user (and administrators); on Unix the file is created with mode `0600`. The token is
//! kept across restarts so adapters that cached it keep working; the port is rewritten on
//! every start because it can fall back to a free port.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::auth::AuthToken;

/// File name inside the DevPulse data directory.
pub const SERVICE_FILE_NAME: &str = "event-service.json";
/// Version of the file format.
const FORMAT_VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ServiceFile {
    version: u32,
    schema_version: u16,
    host: String,
    port: u16,
    token: String,
}

/// Returns the token stored in `path`, or a newly generated one if the file is missing or
/// unreadable. A corrupt file is not an error: the token is simply replaced.
///
/// # Errors
///
/// Fails only if a new token cannot be generated.
pub fn load_or_generate_token(path: &Path) -> Result<AuthToken, crate::auth::TokenError> {
    let existing = fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<ServiceFile>(&bytes).ok())
        .and_then(|file| AuthToken::parse(&file.token).ok());
    match existing {
        Some(token) => Ok(token),
        None => AuthToken::generate(),
    }
}

/// Atomically writes the service file (write to a temporary file, then rename).
///
/// # Errors
///
/// Returns the I/O error if the file cannot be written.
pub fn write_service_file(path: &Path, port: u16, token: &AuthToken) -> io::Result<()> {
    let contents = serde_json::to_vec_pretty(&ServiceFile {
        version: FORMAT_VERSION,
        schema_version: devpulse_events::SCHEMA_VERSION,
        host: "127.0.0.1".to_owned(),
        port,
        token: token.expose().to_owned(),
    })
    .map_err(io::Error::other)?;
    let temp = path.with_extension("json.tmp");
    {
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temp)?;
        file.write_all(&contents)?;
        file.sync_all()?;
    }
    fs::rename(&temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_survives_rewrites_and_port_changes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(SERVICE_FILE_NAME);

        let token = load_or_generate_token(&path).expect("token");
        write_service_file(&path, 1234, &token).expect("write");
        let again = load_or_generate_token(&path).expect("token");
        assert_eq!(again, token);
        write_service_file(&path, 5678, &again).expect("rewrite");

        let file: ServiceFile =
            serde_json::from_slice(&fs::read(&path).expect("read")).expect("json");
        assert_eq!(file.port, 5678);
        assert_eq!(file.host, "127.0.0.1");
        assert_eq!(file.token, token.expose());
        assert!(!path.with_extension("json.tmp").exists());
    }

    #[test]
    fn corrupt_file_gets_a_new_token() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(SERVICE_FILE_NAME);
        fs::write(&path, b"{not json").expect("write");
        assert!(load_or_generate_token(&path).is_ok());
        fs::write(
            &path,
            br#"{"version":1,"schemaVersion":2,"host":"127.0.0.1","port":1,"token":"short"}"#,
        )
        .expect("write");
        assert!(load_or_generate_token(&path).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn file_is_private_to_the_user() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(SERVICE_FILE_NAME);
        write_service_file(&path, 1, &AuthToken::generate().expect("token")).expect("write");
        let mode = fs::metadata(&path).expect("metadata").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
