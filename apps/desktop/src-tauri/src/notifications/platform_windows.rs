//! Windows backend: toast notifications, Focus Assist state, audio playback and speech, all
//! through documented WinRT APIs (no `unsafe`).
//!
//! WinRT is initialized implicitly by the `windows` crate (multithreaded apartment) on
//! whichever thread first activates a class.

use std::sync::mpsc;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde::Serialize;
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::{TypedEventHandler, Uri};
use windows::Media::Core::MediaSource;
use windows::Media::Playback::{MediaPlayer, MediaPlayerAudioCategory};
use windows::Media::SpeechSynthesis::SpeechSynthesizer;
use windows::Security::Credentials::{PasswordCredential, PasswordVault};
use windows::Storage::Streams::{
    DataReader, DataWriter, IRandomAccessStream, InMemoryRandomAccessStream, UnicodeEncoding,
};
use windows::UI::Notifications::{
    NotificationSetting, ToastNotification, ToastNotificationManager, ToastNotificationMode,
};
use windows::Web::Http::{HttpClient, HttpMethod, HttpRequestMessage, HttpStringContent};
use windows::core::{HRESULT, HSTRING, Interface as _};

pub type Error = windows::core::Error;

pub use super::WindowsStatus;

pub const SUPPORTED: bool = true;

/// PowerShell's registered AUMID, used by development builds (see `AppId`).
pub const DEV_APP_ID: &str =
    "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe";

/// Longest a single sound or announcement may play before it is abandoned.
const MAX_PLAYBACK: Duration = Duration::from_secs(30);
/// Recent toasts kept referenced so their click handlers stay registered.
const KEEP_TOASTS: usize = 16;

static RECENT_TOASTS: Mutex<Vec<ToastNotification>> = Mutex::new(Vec::new());

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceInfo {
    pub name: String,
    pub language: String,
}

/// Whether Windows notifications are on for `app_id` (`NotificationSetting`, which also
/// reflects the global switch) and whether Do not disturb / Focus Assist is active
/// (`ToastNotificationMode`, Windows 10 2004+). States that cannot be read count as allowed.
pub fn windows_status(app_id: &str) -> WindowsStatus {
    let notifications_enabled =
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id))
            .and_then(|notifier| notifier.Setting())
            .map_or(true, |setting| setting == NotificationSetting::Enabled);
    let do_not_disturb = ToastNotificationManager::GetDefault()
        .and_then(|manager| manager.NotificationMode())
        .is_ok_and(|mode| mode != ToastNotificationMode::Unrestricted);
    WindowsStatus {
        notifications_enabled,
        do_not_disturb,
    }
}

/// Shows a toast. `on_activate` runs (on a WinRT thread) when the user clicks it while
/// Monarch is running.
pub fn show_toast(
    app_id: &str,
    xml: &str,
    on_activate: Box<dyn Fn() + Send + 'static>,
) -> Result<(), Error> {
    let document = XmlDocument::new()?;
    document.LoadXml(&HSTRING::from(xml))?;
    let toast = ToastNotification::CreateToastNotification(&document)?;
    toast.Activated(&TypedEventHandler::new(move |_, _| {
        on_activate();
        Ok(())
    }))?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id))?.Show(&toast)?;

    let mut recent = RECENT_TOASTS.lock().unwrap_or_else(PoisonError::into_inner);
    if recent.len() >= KEEP_TOASTS {
        recent.remove(0);
    }
    recent.push(toast);
    Ok(())
}

/// Plays a WAV file from memory at `volume` (0.0–1.0) and waits until it finishes.
pub fn play_wav(wav: &[u8], volume: f64) -> Result<(), Error> {
    play_bytes(
        wav,
        "audio/wav",
        volume,
        1.0,
        MediaPlayerAudioCategory::Alerts,
    )
}

/// Plays a recorded MP3 alert sound at `volume` and waits until it finishes.
pub fn play_alert_mp3(mp3: &[u8], volume: f64) -> Result<(), Error> {
    play_bytes(
        mp3,
        "audio/mpeg",
        volume,
        1.0,
        MediaPlayerAudioCategory::Alerts,
    )
}

/// Plays MP3 speech (from ElevenLabs) at `volume` and `rate` (a multiple of normal speed;
/// Windows' playback keeps the pitch) and waits until it finishes.
pub fn play_mp3(mp3: &[u8], volume: f64, rate: f64) -> Result<(), Error> {
    play_bytes(
        mp3,
        "audio/mpeg",
        volume,
        rate,
        MediaPlayerAudioCategory::Speech,
    )
}

fn play_bytes(
    bytes: &[u8],
    content_type: &str,
    volume: f64,
    rate: f64,
    category: MediaPlayerAudioCategory,
) -> Result<(), Error> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.join()?;
    writer.FlushAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    play_stream(
        &stream.cast()?,
        &HSTRING::from(content_type),
        volume,
        rate,
        category,
    )
}

/// Credential Manager entry ("Web Credentials") holding the ElevenLabs API key.
const VAULT_RESOURCE: &str = "Monarch ElevenLabs";
const VAULT_USER: &str = "api-key";
/// `HRESULT_FROM_WIN32(ERROR_NOT_FOUND)`: the vault has no such credential.
const NOT_FOUND: HRESULT = HRESULT(0x8007_0490_u32 as i32);

fn vault_entry(vault: &PasswordVault, resource: &str) -> Result<Option<PasswordCredential>, Error> {
    match vault.Retrieve(&HSTRING::from(resource), &HSTRING::from(VAULT_USER)) {
        Ok(credential) => Ok(Some(credential)),
        Err(error) if error.code() == NOT_FOUND => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn load_secret() -> Result<Option<String>, Error> {
    load_secret_from(VAULT_RESOURCE)
}

pub fn load_secret_from(resource: &str) -> Result<Option<String>, Error> {
    let vault = PasswordVault::new()?;
    let Some(credential) = vault_entry(&vault, resource)? else {
        return Ok(None);
    };
    credential.RetrievePassword()?;
    Ok(Some(credential.Password()?.to_string()))
}

pub fn store_secret(secret: &str) -> Result<(), Error> {
    store_secret_in(VAULT_RESOURCE, secret)
}

pub fn store_secret_in(resource: &str, secret: &str) -> Result<(), Error> {
    let vault = PasswordVault::new()?;
    // Replace rather than add a second entry.
    if let Some(existing) = vault_entry(&vault, resource)? {
        vault.Remove(&existing)?;
    }
    vault.Add(&PasswordCredential::CreatePasswordCredential(
        &HSTRING::from(resource),
        &HSTRING::from(VAULT_USER),
        &HSTRING::from(secret),
    )?)
}

pub fn delete_secret() -> Result<(), Error> {
    delete_secret_in(VAULT_RESOURCE)
}

pub fn delete_secret_in(resource: &str) -> Result<(), Error> {
    let vault = PasswordVault::new()?;
    if let Some(existing) = vault_entry(&vault, resource)? {
        vault.Remove(&existing)?;
    }
    Ok(())
}

/// HTTPS POST of a JSON body through Windows' HTTP stack (system TLS, certificates and proxy).
/// Returns the status and at most `max_bytes` of body. The request runs on a helper thread
/// so a stalled connection cannot hold up announcements beyond `timeout`.
pub fn http_post(
    url: &str,
    headers: &[(&str, &str)],
    json: &str,
    timeout: Duration,
    max_bytes: usize,
) -> Result<(u16, Vec<u8>), Error> {
    let url = url.to_owned();
    let json = json.to_owned();
    let headers: Vec<(String, String)> = headers
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    let (done, result) = mpsc::channel();
    std::thread::Builder::new()
        .name("monarch-http".to_owned())
        .spawn(move || {
            let _ = done.send(send_request(&url, &headers, &json, max_bytes));
        })
        .map_err(|error| Error::new(E_FAIL, error.to_string()))?;
    result
        .recv_timeout(timeout)
        .unwrap_or_else(|_| Err(Error::new(E_TIMEOUT, "the request timed out")))
}

const E_FAIL: HRESULT = HRESULT(0x8000_4005_u32 as i32);
/// `HRESULT_FROM_WIN32(ERROR_TIMEOUT)`.
const E_TIMEOUT: HRESULT = HRESULT(0x8007_05B4_u32 as i32);

fn send_request(
    url: &str,
    headers: &[(String, String)],
    json: &str,
    max_bytes: usize,
) -> Result<(u16, Vec<u8>), Error> {
    let client = HttpClient::new()?;
    let request =
        HttpRequestMessage::Create(&HttpMethod::Post()?, &Uri::CreateUri(&HSTRING::from(url))?)?;
    let request_headers = request.Headers()?;
    for (name, value) in headers {
        request_headers.TryAppendWithoutValidation(&HSTRING::from(name), &HSTRING::from(value))?;
    }
    request.SetContent(
        &HttpStringContent::CreateFromStringWithEncodingAndMediaType(
            &HSTRING::from(json),
            UnicodeEncoding::Utf8,
            &HSTRING::from("application/json"),
        )?,
    )?;
    let response = client.SendRequestAsync(&request)?.join()?;
    let status = u16::try_from(response.StatusCode()?.0).unwrap_or(0);
    let buffer = response.Content()?.ReadAsBufferAsync()?.join()?;
    let length = usize::try_from(buffer.Length()?).unwrap_or(usize::MAX);
    if length > max_bytes {
        return Ok((status, Vec::new()));
    }
    let mut body = vec![0; length];
    DataReader::FromBuffer(&buffer)?.ReadBytes(&mut body)?;
    let _ = client.Close();
    Ok((status, body))
}

/// Speaks `text` with the named voice (or the system default) and waits until it finishes.
/// `rate` is a multiple of the normal speaking rate.
pub fn speak(text: &str, voice: Option<&str>, volume: f64, rate: f64) -> Result<(), Error> {
    let synthesizer = SpeechSynthesizer::new()?;
    if let Some(name) = voice {
        let voices = SpeechSynthesizer::AllVoices()?;
        let mut found = false;
        for index in 0..voices.Size()? {
            let candidate = voices.GetAt(index)?;
            if candidate.DisplayName()? == name {
                synthesizer.SetVoice(&candidate)?;
                found = true;
                break;
            }
        }
        if !found {
            tracing::debug!(
                voice = name,
                "selected voice not installed; using the default"
            );
        }
    }
    synthesizer.Options()?.SetSpeakingRate(rate)?;
    let speech = synthesizer
        .SynthesizeTextToStreamAsync(&HSTRING::from(text))?
        .join()?;
    let content_type = speech.ContentType()?;
    play_stream(
        &speech.cast()?,
        &content_type,
        volume,
        1.0,
        MediaPlayerAudioCategory::Speech,
    )
}

/// Installed speech voices.
pub fn voices() -> Vec<VoiceInfo> {
    let list = || -> Result<Vec<VoiceInfo>, Error> {
        let voices = SpeechSynthesizer::AllVoices()?;
        let mut out = Vec::new();
        for index in 0..voices.Size()? {
            let voice = voices.GetAt(index)?;
            out.push(VoiceInfo {
                name: voice.DisplayName()?.to_string(),
                language: voice.Language()?.to_string(),
            });
        }
        out.sort_by(|a, b| a.language.cmp(&b.language).then(a.name.cmp(&b.name)));
        Ok(out)
    };
    list().unwrap_or_else(|error| {
        tracing::warn!(%error, "could not list speech voices");
        Vec::new()
    })
}

fn play_stream(
    stream: &IRandomAccessStream,
    content_type: &HSTRING,
    volume: f64,
    rate: f64,
    category: MediaPlayerAudioCategory,
) -> Result<(), Error> {
    let player = MediaPlayer::new()?;
    if (rate - 1.0).abs() > f64::EPSILON {
        player
            .PlaybackSession()?
            .SetPlaybackRate(rate.clamp(0.5, 2.0))?;
    }
    // Keep alerts out of the Windows media overlay and media keys.
    player.CommandManager()?.SetIsEnabled(false)?;
    player.SetAudioCategory(category)?;
    player.SetVolume(volume.clamp(0.0, 1.0))?;

    let (done, finished) = mpsc::channel::<bool>();
    let failed = done.clone();
    player.MediaEnded(&TypedEventHandler::new(move |_, _| {
        let _ = done.send(true);
        Ok(())
    }))?;
    player.MediaFailed(&TypedEventHandler::new(move |_, _| {
        let _ = failed.send(false);
        Ok(())
    }))?;

    player.SetSource(&MediaSource::CreateFromStream(stream, content_type)?)?;
    player.Play()?;
    let result = finished.recv_timeout(MAX_PLAYBACK);
    player.Close()?;
    match result {
        Ok(true) => Ok(()),
        Ok(false) => Err(Error::new(E_FAIL, "media playback failed")),
        Err(_) => {
            tracing::warn!("audio playback timed out");
            Ok(())
        }
    }
}

/// Real WinRT calls. Ignored by default because they make sound and show a notification;
/// run on Windows with `cargo test -p monarch-desktop -- --ignored winrt`.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "plays audio and shows a Windows notification"]
    fn winrt_backend_smoke_test() {
        println!("windows status: {:?}", windows_status(DEV_APP_ID));

        let installed = voices();
        println!("voices: {installed:?}");
        assert!(!installed.is_empty(), "Windows ships at least one voice");

        play_wav(
            &monarch_notify::chime::wav(monarch_notify::Priority::High),
            0.5,
        )
        .expect("chime plays");
        for sound in [
            monarch_notify::AlertSound::Permission,
            monarch_notify::AlertSound::Important,
            monarch_notify::AlertSound::Notification,
        ] {
            play_alert_mp3(super::super::sounds::mp3(sound), 0.5).expect("recorded sound plays");
        }
        speak(
            "Your tests have passed.",
            installed.first().map(|v| v.name.as_str()),
            0.6,
            1.0,
        )
        .expect("speech plays");
        speak("Unknown voice falls back.", Some("No Such Voice"), 0.6, 1.2)
            .expect("speech with a missing voice plays");

        show_toast(
            DEV_APP_ID,
            "<toast><visual><binding template=\"ToastGeneric\"><text>Monarch test</text>\
             <text>WinRT notification smoke test</text></binding></visual>\
             <audio silent=\"true\"/></toast>",
            Box::new(|| {}),
        )
        .expect("toast shows");
        assert!(show_toast(DEV_APP_ID, "<toast><unclosed>", Box::new(|| {})).is_err());
    }

    #[test]
    #[ignore = "writes to Windows Credential Manager (a separate test entry)"]
    fn winrt_credential_vault_round_trip() {
        const TEST_RESOURCE: &str = "Monarch ElevenLabs (test)";
        delete_secret_in(TEST_RESOURCE).expect("clean start");
        assert_eq!(load_secret_from(TEST_RESOURCE).expect("load"), None);
        store_secret_in(TEST_RESOURCE, "sk_first").expect("store");
        store_secret_in(TEST_RESOURCE, "sk_second").expect("replace");
        assert_eq!(
            load_secret_from(TEST_RESOURCE).expect("load").as_deref(),
            Some("sk_second")
        );
        delete_secret_in(TEST_RESOURCE).expect("delete");
        assert_eq!(load_secret_from(TEST_RESOURCE).expect("load"), None);
    }

    #[test]
    #[ignore = "contacts api.elevenlabs.io with an invalid key"]
    fn winrt_https_post_reaches_elevenlabs() {
        let (status, body) = http_post(
            &super::super::elevenlabs::request_url(monarch_notify::DEFAULT_ELEVENLABS_VOICE_ID),
            &[("xi-api-key", "invalid-test-key"), ("Accept", "audio/mpeg")],
            &super::super::elevenlabs::request_body("test"),
            Duration::from_secs(15),
            64 * 1024,
        )
        .expect("HTTPS request completes");
        println!("status {status}, {} body bytes", body.len());
        assert_eq!(status, 401, "an invalid key is rejected");
    }
}
