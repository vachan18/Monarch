//! Fallback for non-Windows builds (CI and development on other systems). Monarch targets
//! Windows; elsewhere notifications are recorded in the history but never shown or played.

use serde::Serialize;

pub use super::WindowsStatus;

#[derive(Debug, thiserror::Error)]
#[error("desktop notifications and audio are only implemented on Windows")]
pub struct Error;

pub const SUPPORTED: bool = false;

pub const DEV_APP_ID: &str = "monarch-dev";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceInfo {
    pub name: String,
    pub language: String,
}

pub fn windows_status(_app_id: &str) -> WindowsStatus {
    WindowsStatus {
        notifications_enabled: false,
        do_not_disturb: false,
    }
}

pub fn show_toast(
    _app_id: &str,
    _xml: &str,
    _on_activate: Box<dyn Fn() + Send + 'static>,
) -> Result<(), Error> {
    Err(Error)
}

pub fn play_wav(_wav: &[u8], _volume: f64) -> Result<(), Error> {
    Err(Error)
}

pub fn speak(_text: &str, _voice: Option<&str>, _volume: f64, _rate: f64) -> Result<(), Error> {
    Err(Error)
}

pub fn voices() -> Vec<VoiceInfo> {
    Vec::new()
}

pub fn play_mp3(_mp3: &[u8], _volume: f64, _rate: f64) -> Result<(), Error> {
    Err(Error)
}

pub fn load_secret() -> Result<Option<String>, Error> {
    Ok(None)
}

pub fn store_secret(_secret: &str) -> Result<(), Error> {
    Err(Error)
}

pub fn delete_secret() -> Result<(), Error> {
    Ok(())
}

pub fn http_post(
    _url: &str,
    _headers: &[(&str, &str)],
    _json: &str,
    _timeout: std::time::Duration,
    _max_bytes: usize,
) -> Result<(u16, Vec<u8>), Error> {
    Err(Error)
}

pub fn play_alert_mp3(_mp3: &[u8], _volume: f64) -> Result<(), Error> {
    Err(Error)
}

pub fn load_secret_from(_resource: &str) -> Result<Option<String>, Error> {
    Ok(None)
}

pub fn store_secret_in(_resource: &str, _secret: &str) -> Result<(), Error> {
    Err(Error)
}

pub fn delete_secret_in(_resource: &str) -> Result<(), Error> {
    Ok(())
}
