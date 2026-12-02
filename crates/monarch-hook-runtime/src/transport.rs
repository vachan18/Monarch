//! Delivers events to the local Monarch event service.
//!
//! The hook process is short-lived and synchronous, so it uses a minimal blocking HTTP/1.1
//! client over a loopback TCP connection instead of an async runtime. It only ever connects to
//! `127.0.0.1`, whatever the service file says, and every step has a timeout so a hung service
//! cannot keep the hook running.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

/// Name of the file the desktop app writes with the service port and token.
pub const SERVICE_FILE_NAME: &str = "event-service.json";
/// Length of the hex-encoded bearer token.
const TOKEN_HEX_LEN: usize = 64;
/// Largest service file read.
const MAX_SERVICE_FILE_BYTES: u64 = 4096;
/// Largest response read; only the status line is used.
const MAX_RESPONSE_BYTES: usize = 8 * 1024;

/// Where and how to reach the event service.
#[derive(Clone, PartialEq, Eq)]
pub struct ServiceInfo {
    pub port: u16,
    token: String,
}

impl std::fmt::Debug for ServiceInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServiceInfo")
            .field("port", &self.port)
            .field("token", &"[REDACTED]")
            .finish()
    }
}

impl ServiceInfo {
    /// Builds service info from a port and a 64-character hex token.
    #[must_use]
    pub fn new(port: u16, token: &str) -> Option<Self> {
        let valid = port != 0
            && token.len() == TOKEN_HEX_LEN
            && token.chars().all(|c| c.is_ascii_hexdigit());
        valid.then(|| Self {
            port,
            token: token.to_owned(),
        })
    }
}

#[derive(Deserialize)]
struct ServiceFile {
    port: u16,
    token: String,
}

/// Why the service could not be located.
#[derive(Debug, thiserror::Error)]
pub enum ServiceFileError {
    #[error("Monarch has not been started yet (no service file)")]
    Missing,
    #[error("the service file could not be read: {0}")]
    Unreadable(String),
}

/// Reads `event-service.json` from the Monarch data directory.
///
/// # Errors
///
/// [`ServiceFileError::Missing`] if the file does not exist, otherwise
/// [`ServiceFileError::Unreadable`].
pub fn read_service_file(data_dir: &Path) -> Result<ServiceInfo, ServiceFileError> {
    let path = data_dir.join(SERVICE_FILE_NAME);
    let file = match std::fs::File::open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(ServiceFileError::Missing);
        }
        Err(error) => return Err(ServiceFileError::Unreadable(error.kind().to_string())),
    };
    let mut bytes = Vec::new();
    file.take(MAX_SERVICE_FILE_BYTES)
        .read_to_end(&mut bytes)
        .map_err(|error| ServiceFileError::Unreadable(error.kind().to_string()))?;
    let file: ServiceFile = serde_json::from_slice(&bytes)
        .map_err(|_| ServiceFileError::Unreadable("invalid JSON".to_owned()))?;
    ServiceInfo::new(file.port, &file.token)
        .ok_or_else(|| ServiceFileError::Unreadable("invalid port or token".to_owned()))
}

/// Timeouts for one request.
#[derive(Debug, Clone, Copy)]
pub struct Timeouts {
    /// Loopback connections succeed in well under a millisecond when the service runs; this
    /// mainly bounds the wait when nothing listens (Windows retries refused connections).
    pub connect: Duration,
    /// Covers the engine's own submit timeout (5 s) plus margin.
    pub io: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            connect: Duration::from_millis(500),
            io: Duration::from_secs(7),
        }
    }
}

/// What happened to one delivery attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Delivery {
    /// Stored (202) or already stored (200).
    Delivered,
    /// The service refused the event for good (invalid, too large, …). Retrying cannot help.
    Rejected { status: u16 },
    /// Not stored now, but a later attempt can succeed.
    Retry { reason: String },
}

/// Posts one serialized event to `POST /v1/events`.
#[must_use]
pub fn post_event(service: &ServiceInfo, body: &[u8], timeouts: Timeouts) -> Delivery {
    match send(service, body, timeouts) {
        Ok(status) => classify(status),
        Err(error) => Delivery::Retry {
            reason: describe_io_error(&error),
        },
    }
}

fn classify(status: u16) -> Delivery {
    match status {
        200..=299 => Delivery::Delivered,
        // Invalid JSON/event, wrong host, too large, wrong media type, failed validation.
        400 | 403 | 413 | 415 | 422 => Delivery::Rejected { status },
        // 401: the token may have been regenerated or another program holds the port.
        401 => Delivery::Retry {
            reason: "the event service rejected the token".to_owned(),
        },
        503 => Delivery::Retry {
            reason: "the event service is busy".to_owned(),
        },
        status => Delivery::Retry {
            reason: format!("the event service answered HTTP {status}"),
        },
    }
}

fn send(service: &ServiceInfo, body: &[u8], timeouts: Timeouts) -> std::io::Result<u16> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, service.port));
    let mut stream = TcpStream::connect_timeout(&address, timeouts.connect)?;
    stream.set_read_timeout(Some(timeouts.io))?;
    stream.set_write_timeout(Some(timeouts.io))?;
    stream.set_nodelay(true)?;

    let head = format!(
        "POST /v1/events HTTP/1.1\r\n\
         Host: 127.0.0.1:{port}\r\n\
         Authorization: Bearer {token}\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {length}\r\n\
         Connection: close\r\n\r\n",
        port = service.port,
        token = service.token,
        length = body.len(),
    );
    let mut request = Vec::with_capacity(head.len() + body.len());
    request.extend_from_slice(head.as_bytes());
    request.extend_from_slice(body);
    stream.write_all(&request)?;
    stream.flush()?;

    // Read until the status line is complete; the rest of the response is not needed.
    let mut response = Vec::with_capacity(256);
    let mut chunk = [0_u8; 512];
    loop {
        if let Some(status) = parse_status_line(&response) {
            return status;
        }
        if response.len() >= MAX_RESPONSE_BYTES {
            break;
        }
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        response.extend_from_slice(&chunk[..read]);
    }
    parse_status_line(&response).unwrap_or_else(|| {
        Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "incomplete HTTP response",
        ))
    })
}

/// `Some(Ok(status))` once a complete `HTTP/1.x NNN …` line has been received.
fn parse_status_line(response: &[u8]) -> Option<std::io::Result<u16>> {
    let end = response.windows(2).position(|pair| pair == b"\r\n")?;
    let line = std::str::from_utf8(&response[..end]).ok();
    let status = line
        .and_then(|line| line.strip_prefix("HTTP/1."))
        .and_then(|rest| rest.split(' ').nth(1))
        .and_then(|code| code.parse::<u16>().ok());
    Some(status.ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, "invalid HTTP status line")
    }))
}

fn describe_io_error(error: &std::io::Error) -> String {
    use std::io::ErrorKind;
    match error.kind() {
        ErrorKind::ConnectionRefused => "Monarch is not running".to_owned(),
        ErrorKind::TimedOut | ErrorKind::WouldBlock => {
            "the event service did not answer in time".to_owned()
        }
        kind => format!("could not reach the event service ({kind})"),
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::thread;

    use super::*;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    /// A one-shot server that records the request and answers with `response`.
    fn serve_once(response: &'static str) -> (u16, thread::JoinHandle<String>) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("timeout");
            let mut request = Vec::new();
            let mut chunk = [0_u8; 1024];
            // Read headers and the 2-byte body `{}`.
            while !request.ends_with(b"\r\n\r\n{}") {
                let read = stream.read(&mut chunk).expect("read");
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&chunk[..read]);
            }
            stream.write_all(response.as_bytes()).expect("write");
            String::from_utf8(request).expect("utf-8")
        });
        (port, handle)
    }

    #[test]
    fn sends_an_authenticated_request_to_loopback() {
        let (port, server) = serve_once("HTTP/1.1 202 Accepted\r\ncontent-length: 0\r\n\r\n");
        let service = ServiceInfo::new(port, TOKEN).expect("service");
        assert_eq!(
            post_event(&service, b"{}", Timeouts::default()),
            Delivery::Delivered
        );
        let request = server.join().expect("server");
        assert!(request.starts_with("POST /v1/events HTTP/1.1\r\n"));
        assert!(request.contains(&format!("Host: 127.0.0.1:{port}\r\n")));
        assert!(request.contains(&format!("Authorization: Bearer {TOKEN}\r\n")));
        assert!(request.contains("Content-Length: 2\r\n"));
    }

    #[test]
    fn classifies_statuses() {
        for (response, expected) in [
            ("HTTP/1.1 200 OK\r\n\r\n", "delivered"),
            ("HTTP/1.1 422 Unprocessable Entity\r\n\r\n", "rejected"),
            ("HTTP/1.1 503 Service Unavailable\r\n\r\n", "retry"),
            ("HTTP/1.1 401 Unauthorized\r\n\r\n", "retry"),
            ("garbage\r\n\r\n", "retry"),
        ] {
            let (port, server) = serve_once(response);
            let service = ServiceInfo::new(port, TOKEN).expect("service");
            let delivery = post_event(&service, b"{}", Timeouts::default());
            let actual = match delivery {
                Delivery::Delivered => "delivered",
                Delivery::Rejected { .. } => "rejected",
                Delivery::Retry { .. } => "retry",
            };
            assert_eq!(actual, expected, "{response:?}");
            server.join().expect("server");
        }
    }

    #[test]
    fn unreachable_service_is_retryable() {
        // Bind and drop to get a port that is very likely closed.
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .expect("bind")
            .local_addr()
            .expect("addr")
            .port();
        let service = ServiceInfo::new(port, TOKEN).expect("service");
        assert!(matches!(
            post_event(&service, b"{}", Timeouts::default()),
            Delivery::Retry { .. }
        ));
    }

    #[test]
    fn reads_and_validates_the_service_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(matches!(
            read_service_file(dir.path()),
            Err(ServiceFileError::Missing)
        ));
        let path = dir.path().join(SERVICE_FILE_NAME);
        std::fs::write(
            &path,
            format!(
                r#"{{"version":1,"schemaVersion":2,"host":"127.0.0.1","port":47821,"token":"{TOKEN}"}}"#
            ),
        )
        .expect("write");
        let service = read_service_file(dir.path()).expect("service");
        assert_eq!(service.port, 47821);
        assert!(!format!("{service:?}").contains(TOKEN));

        std::fs::write(&path, r#"{"port":47821,"token":"short"}"#).expect("write");
        assert!(matches!(
            read_service_file(dir.path()),
            Err(ServiceFileError::Unreadable(_))
        ));
    }
}
