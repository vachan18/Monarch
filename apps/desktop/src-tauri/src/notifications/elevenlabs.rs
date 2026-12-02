//! ElevenLabs text-to-speech for announcements.
//!
//! Announcements are a small, fixed set of generic phrases ("Claude Code has completed its
//! task."), so each phrase is synthesized once and cached on disk; later announcements play
//! from the cache without contacting ElevenLabs. Nothing else is sent: no summaries, paths or
//! tool output (see `monarch_notify::classify`).
//!
//! The API key lives in Windows Credential Manager. It is never written to the settings
//! document or logs, and never returned to the UI. Every failure (no key, offline, rejected
//! key, plan limits) falls back to the local Windows voice.
//!
//! API: `POST https://api.elevenlabs.io/v1/text-to-speech/{voice_id}` with an `xi-api-key`
//! header and a JSON body `{ "text", "model_id" }`; the response body is the audio file.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use monarch_notify::is_valid_elevenlabs_voice_id;
use serde::Serialize;

use super::platform;

const API_BASE: &str = "https://api.elevenlabs.io";
/// ElevenLabs' default text-to-speech model.
pub const MODEL_ID: &str = "eleven_multilingual_v2";
/// Available on every plan; MP3 plays through Windows' `MediaPlayer`.
pub const OUTPUT_FORMAT: &str = "mp3_44100_128";
pub const AUDIO_CONTENT_TYPE: &str = "audio/mpeg";
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// A short phrase is well under 100 KB; anything far larger is not a valid answer.
pub const MAX_AUDIO_BYTES: usize = 2 * 1024 * 1024;
/// Longest text sent; announcements are one short sentence.
const MAX_TEXT_CHARS: usize = 300;
/// Cached phrases kept on disk (oldest removed first).
const MAX_CACHE_FILES: usize = 200;
const MAX_KEY_LEN: usize = 256;
const CACHE_DIR: &str = "voice-cache";

/// Why ElevenLabs could not provide audio. Messages are safe to show and log: they never
/// contain the key or response bodies.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CloudError {
    #[error("no ElevenLabs API key is saved")]
    NoKey,
    #[error("the ElevenLabs voice ID is not valid")]
    InvalidVoiceId,
    #[error("ElevenLabs rejected the API key (HTTP {0})")]
    Unauthorized(u16),
    #[error("ElevenLabs needs a paid plan or more credits for this request (HTTP {0})")]
    Plan(u16),
    #[error("ElevenLabs rate or usage limit reached (HTTP 429)")]
    RateLimited,
    #[error(
        "ElevenLabs could not use this voice (HTTP {0}). Voice Library voices need a paid plan for API use"
    )]
    VoiceRejected(u16),
    #[error("ElevenLabs request failed (HTTP {0})")]
    Http(u16),
    #[error("could not reach ElevenLabs: {0}")]
    Network(String),
    #[error("ElevenLabs returned no usable audio")]
    InvalidAudio,
}

impl CloudError {
    fn from_status(status: u16) -> Self {
        match status {
            401 | 403 => Self::Unauthorized(status),
            402 => Self::Plan(status),
            429 => Self::RateLimited,
            400 | 404 | 422 => Self::VoiceRejected(status),
            other => Self::Http(other),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KeyError {
    #[error("the API key is empty")]
    Empty,
    #[error("the API key is too long or contains spaces or invalid characters")]
    Invalid,
    #[error("could not access Windows Credential Manager: {0}")]
    Store(String),
}

/// Trims and checks a pasted API key.
pub fn validate_api_key(key: &str) -> Result<String, KeyError> {
    let key = key.trim();
    if key.is_empty() {
        return Err(KeyError::Empty);
    }
    if key.len() > MAX_KEY_LEN || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(KeyError::Invalid);
    }
    Ok(key.to_owned())
}

/// The request URL for `voice_id`, which must already be validated.
#[must_use]
pub fn request_url(voice_id: &str) -> String {
    format!("{API_BASE}/v1/text-to-speech/{voice_id}?output_format={OUTPUT_FORMAT}")
}

#[must_use]
pub fn request_body(text: &str) -> String {
    serde_json::json!({ "text": text, "model_id": MODEL_ID }).to_string()
}

/// File name of the cached audio for `(voice, text)`. Includes the model and format, so a
/// change to either never plays stale audio. FNV-1a: stable across builds, no extra crates.
#[must_use]
pub fn cache_file_name(voice_id: &str, text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in ["v1", MODEL_ID, OUTPUT_FORMAT, voice_id, text] {
        for byte in part.bytes().chain(std::iter::once(0)) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{hash:016x}.mp3")
}

/// MP3 data starts with an ID3 tag or an MPEG frame sync.
fn looks_like_mp3(bytes: &[u8]) -> bool {
    bytes.starts_with(b"ID3") || (bytes.len() > 2 && bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0)
}

/// What the settings screen shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudStatus {
    pub supported: bool,
    pub key_configured: bool,
    /// The last problem, cleared by the next success or a key change.
    pub last_error: Option<String>,
}

/// Where the key is kept. Injected so tests never touch the real Credential Manager.
pub trait SecretStore: Send + Sync {
    fn load(&self) -> Result<Option<String>, String>;
    fn save(&self, key: &str) -> Result<(), String>;
    fn delete(&self) -> Result<(), String>;
}

/// Sends one request. Injected so tests never contact ElevenLabs.
pub trait Transport: Send + Sync {
    /// Returns the HTTP status and body.
    fn post(&self, url: &str, api_key: &str, json: &str) -> Result<(u16, Vec<u8>), String>;
}

pub struct PlatformSecrets;

impl SecretStore for PlatformSecrets {
    fn load(&self) -> Result<Option<String>, String> {
        platform::load_secret().map_err(|e| e.to_string())
    }
    fn save(&self, key: &str) -> Result<(), String> {
        platform::store_secret(key).map_err(|e| e.to_string())
    }
    fn delete(&self) -> Result<(), String> {
        platform::delete_secret().map_err(|e| e.to_string())
    }
}

pub struct PlatformTransport;

impl Transport for PlatformTransport {
    fn post(&self, url: &str, api_key: &str, json: &str) -> Result<(u16, Vec<u8>), String> {
        platform::http_post(
            url,
            &[("xi-api-key", api_key), ("Accept", AUDIO_CONTENT_TYPE)],
            json,
            REQUEST_TIMEOUT,
            MAX_AUDIO_BYTES,
        )
        .map_err(|e| e.to_string())
    }
}

#[derive(Default)]
struct State {
    /// `None` until first read from the secret store.
    key: Option<Option<String>>,
    last_error: Option<String>,
}

pub struct ElevenLabs {
    cache_dir: PathBuf,
    secrets: Box<dyn SecretStore>,
    transport: Box<dyn Transport>,
    state: Mutex<State>,
    on_status_change: Box<dyn Fn() + Send + Sync>,
}

impl ElevenLabs {
    pub fn new(
        data_dir: &Path,
        secrets: Box<dyn SecretStore>,
        transport: Box<dyn Transport>,
        on_status_change: Box<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            cache_dir: data_dir.join(CACHE_DIR),
            secrets,
            transport,
            state: Mutex::new(State::default()),
            on_status_change,
        }
    }

    pub fn status(&self) -> CloudStatus {
        let key_configured = self.key().is_some();
        CloudStatus {
            supported: platform::SUPPORTED,
            key_configured,
            last_error: self.lock().last_error.clone(),
        }
    }

    pub fn set_key(&self, key: &str) -> Result<(), KeyError> {
        let key = validate_api_key(key)?;
        self.secrets.save(&key).map_err(KeyError::Store)?;
        let mut state = self.lock();
        state.key = Some(Some(key));
        state.last_error = None;
        drop(state);
        (self.on_status_change)();
        Ok(())
    }

    pub fn remove_key(&self) -> Result<(), KeyError> {
        self.secrets.delete().map_err(KeyError::Store)?;
        let mut state = self.lock();
        state.key = Some(None);
        state.last_error = None;
        drop(state);
        (self.on_status_change)();
        Ok(())
    }

    /// MP3 audio for `text` in `voice_id`, from the cache or from ElevenLabs. Blocking.
    pub fn synthesize(&self, voice_id: &str, text: &str) -> Result<Vec<u8>, CloudError> {
        let result = self.synthesize_inner(voice_id, text);
        let message = result.as_ref().err().map(ToString::to_string);
        let mut state = self.lock();
        let changed = state.last_error != message;
        state.last_error = message;
        drop(state);
        if changed {
            (self.on_status_change)();
        }
        result
    }

    fn synthesize_inner(&self, voice_id: &str, text: &str) -> Result<Vec<u8>, CloudError> {
        if !is_valid_elevenlabs_voice_id(voice_id) {
            return Err(CloudError::InvalidVoiceId);
        }
        let text: String = text.chars().take(MAX_TEXT_CHARS).collect();
        let path = self.cache_dir.join(cache_file_name(voice_id, &text));
        if let Ok(bytes) = std::fs::read(&path)
            && looks_like_mp3(&bytes)
        {
            return Ok(bytes);
        }

        let key = self.key().ok_or(CloudError::NoKey)?;
        let (status, bytes) = self
            .transport
            .post(&request_url(voice_id), &key, &request_body(&text))
            .map_err(CloudError::Network)?;
        if status != 200 {
            return Err(CloudError::from_status(status));
        }
        if bytes.is_empty() || bytes.len() > MAX_AUDIO_BYTES || !looks_like_mp3(&bytes) {
            return Err(CloudError::InvalidAudio);
        }
        if let Err(error) = self.store(&path, &bytes) {
            tracing::warn!(%error, "could not cache synthesized speech");
        }
        Ok(bytes)
    }

    fn key(&self) -> Option<String> {
        let mut state = self.lock();
        if state.key.is_none() {
            state.key = Some(self.secrets.load().unwrap_or_else(|error| {
                tracing::warn!(%error, "could not read the ElevenLabs API key");
                None
            }));
        }
        state.key.clone().flatten()
    }

    /// Writes atomically (temp file + rename), then keeps the cache bounded.
    fn store(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.cache_dir)?;
        let temp = path.with_extension("tmp");
        std::fs::write(&temp, bytes)?;
        std::fs::rename(&temp, path)?;
        prune(&self.cache_dir, MAX_CACHE_FILES)
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Deletes the oldest `.mp3` files beyond `keep`.
fn prune(dir: &Path, keep: usize) -> std::io::Result<()> {
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "mp3"))
        .filter_map(|path| {
            let modified = path.metadata().and_then(|m| m.modified()).ok()?;
            Some((modified, path))
        })
        .collect();
    if files.len() <= keep {
        return Ok(());
    }
    files.sort();
    for (_, path) in &files[..files.len() - keep] {
        let _ = std::fs::remove_file(path);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    const MP3: &[u8] = b"ID3\x04\x00fake-mp3-audio";

    #[derive(Default)]
    struct MemorySecrets(Mutex<Option<String>>);

    impl SecretStore for Arc<MemorySecrets> {
        fn load(&self) -> Result<Option<String>, String> {
            Ok(self.0.lock().expect("lock").clone())
        }
        fn save(&self, key: &str) -> Result<(), String> {
            *self.0.lock().expect("lock") = Some(key.to_owned());
            Ok(())
        }
        fn delete(&self) -> Result<(), String> {
            *self.0.lock().expect("lock") = None;
            Ok(())
        }
    }

    struct FakeTransport {
        status: u16,
        body: Vec<u8>,
        calls: AtomicUsize,
        last: Mutex<Option<(String, String, String)>>,
    }

    impl Transport for Arc<FakeTransport> {
        fn post(&self, url: &str, key: &str, json: &str) -> Result<(u16, Vec<u8>), String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            *self.last.lock().expect("lock") = Some((url.into(), key.into(), json.into()));
            Ok((self.status, self.body.clone()))
        }
    }

    fn client(
        dir: &Path,
        status: u16,
        body: &[u8],
        key: Option<&str>,
    ) -> (ElevenLabs, Arc<FakeTransport>, Arc<AtomicUsize>) {
        let secrets = Arc::new(MemorySecrets(Mutex::new(key.map(str::to_owned))));
        let transport = Arc::new(FakeTransport {
            status,
            body: body.to_vec(),
            calls: AtomicUsize::new(0),
            last: Mutex::new(None),
        });
        let notified = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&notified);
        let client = ElevenLabs::new(
            dir,
            Box::new(secrets),
            Box::new(Arc::clone(&transport)),
            Box::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
            }),
        );
        (client, transport, notified)
    }

    #[test]
    fn builds_the_documented_request() {
        assert_eq!(
            request_url("ibbx9zDYGvLgtYzRbqqG"),
            "https://api.elevenlabs.io/v1/text-to-speech/ibbx9zDYGvLgtYzRbqqG?output_format=mp3_44100_128"
        );
        let body: serde_json::Value =
            serde_json::from_str(&request_body("Say \"hi\"\n")).expect("json");
        assert_eq!(body["text"], "Say \"hi\"\n");
        assert_eq!(body["model_id"], "eleven_multilingual_v2");
    }

    #[test]
    fn validates_api_keys() {
        assert_eq!(
            validate_api_key("  sk_abc123  ").as_deref(),
            Ok("sk_abc123")
        );
        assert_eq!(validate_api_key("   "), Err(KeyError::Empty));
        assert_eq!(validate_api_key("sk abc"), Err(KeyError::Invalid));
        assert_eq!(validate_api_key("sk\u{0}"), Err(KeyError::Invalid));
        assert_eq!(validate_api_key(&"k".repeat(257)), Err(KeyError::Invalid));
    }

    #[test]
    fn cache_names_are_stable_and_distinct() {
        let a = cache_file_name("voice", "Your build has failed.");
        assert_eq!(a, cache_file_name("voice", "Your build has failed."));
        assert_ne!(a, cache_file_name("voice", "Your tests have failed."));
        assert_ne!(a, cache_file_name("other", "Your build has failed."));
        assert!(a.ends_with(".mp3") && a.len() == 20);
    }

    #[test]
    fn maps_http_errors_to_actionable_messages() {
        assert_eq!(CloudError::from_status(401), CloudError::Unauthorized(401));
        assert_eq!(CloudError::from_status(402), CloudError::Plan(402));
        assert_eq!(CloudError::from_status(429), CloudError::RateLimited);
        assert_eq!(CloudError::from_status(422), CloudError::VoiceRejected(422));
        assert_eq!(CloudError::from_status(500), CloudError::Http(500));
        assert!(
            CloudError::VoiceRejected(404)
                .to_string()
                .contains("paid plan")
        );
    }

    #[test]
    fn synthesizes_once_then_plays_from_the_cache() {
        let dir = tempfile::tempdir().expect("dir");
        let (client, transport, _) = client(dir.path(), 200, MP3, Some("sk_test"));
        let text = "Claude Code has completed its task.";
        assert_eq!(
            client.synthesize("ibbx9zDYGvLgtYzRbqqG", text).as_deref(),
            Ok(MP3)
        );
        let (url, key, json) = transport
            .last
            .lock()
            .expect("lock")
            .clone()
            .expect("called");
        assert!(url.contains("/v1/text-to-speech/ibbx9zDYGvLgtYzRbqqG"));
        assert_eq!(key, "sk_test");
        assert!(json.contains(text));

        assert_eq!(
            client.synthesize("ibbx9zDYGvLgtYzRbqqG", text).as_deref(),
            Ok(MP3)
        );
        assert_eq!(
            transport.calls.load(Ordering::SeqCst),
            1,
            "second call is cached"
        );
        assert_eq!(client.status().last_error, None);
    }

    #[test]
    fn errors_are_reported_and_never_cached() {
        let dir = tempfile::tempdir().expect("dir");
        let (client, transport, notified) = client(dir.path(), 401, b"{}", Some("sk_bad"));
        assert_eq!(
            client.synthesize("voice1", "hello"),
            Err(CloudError::Unauthorized(401))
        );
        let status = client.status();
        assert!(status.key_configured);
        assert_eq!(
            status.last_error.as_deref(),
            Some("ElevenLabs rejected the API key (HTTP 401)")
        );
        assert_eq!(notified.load(Ordering::SeqCst), 1);
        // The same error again does not notify again; nothing was cached.
        let _ = client.synthesize("voice1", "hello");
        assert_eq!(notified.load(Ordering::SeqCst), 1);
        assert_eq!(transport.calls.load(Ordering::SeqCst), 2);
        assert!(!dir.path().join(CACHE_DIR).exists());
    }

    #[test]
    fn rejects_non_audio_responses_and_unsafe_voice_ids() {
        let dir = tempfile::tempdir().expect("dir");
        let (client, transport, _) = client(dir.path(), 200, b"<html>", Some("sk"));
        assert_eq!(client.synthesize("v", "hi"), Err(CloudError::InvalidAudio));
        assert_eq!(
            client.synthesize("../v1/user", "hi"),
            Err(CloudError::InvalidVoiceId)
        );
        assert_eq!(transport.calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn without_a_key_nothing_is_sent() {
        let dir = tempfile::tempdir().expect("dir");
        let (client, transport, _) = client(dir.path(), 200, MP3, None);
        assert_eq!(client.synthesize("v", "hi"), Err(CloudError::NoKey));
        assert_eq!(transport.calls.load(Ordering::SeqCst), 0);
        assert!(!client.status().key_configured);

        client.set_key(" sk_new ").expect("save");
        assert!(client.status().key_configured);
        assert_eq!(client.synthesize("v", "hi").as_deref(), Ok(MP3));
        client.remove_key().expect("remove");
        assert!(!client.status().key_configured);
        assert_eq!(client.set_key(""), Err(KeyError::Empty));
    }

    #[test]
    fn prune_keeps_the_newest_files() {
        let dir = tempfile::tempdir().expect("dir");
        for n in 0..5 {
            std::fs::write(dir.path().join(format!("{n}.mp3")), b"x").expect("write");
            std::thread::sleep(Duration::from_millis(15));
        }
        std::fs::write(dir.path().join("keep.txt"), b"x").expect("write");
        prune(dir.path(), 2).expect("prune");
        let mut left: Vec<_> = std::fs::read_dir(dir.path())
            .expect("read")
            .map(|e| e.expect("entry").file_name().into_string().expect("utf8"))
            .collect();
        left.sort();
        assert_eq!(left, ["3.mp3", "4.mp3", "keep.txt"]);
    }
}
