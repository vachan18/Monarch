//! Desktop preferences (widget, notifications) persisted in the `app_settings` table.
//!
//! The in-memory copy is the source of truth while the app runs. Changes are written to SQLite
//! by a background task after a short quiet period, so dragging the widget (which reports many
//! positions per second) causes one write, not hundreds. Shutdown performs a final flush.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use monarch_insights::InsightPreferences;
use monarch_notify::NotificationPreferences;
use monarch_storage::{Database, StorageError};
use serde::{Deserialize, Deserializer, Serialize};
use tokio::sync::Notify;

use crate::placement::Point;

const SETTINGS_KEY: &str = "desktop.preferences";
const WRITE_DEBOUNCE: Duration = Duration::from_millis(500);

/// Saved top-left corner of the widget, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetPosition {
    pub x: i32,
    pub y: i32,
}

impl From<WidgetPosition> for Point {
    fn from(position: WidgetPosition) -> Self {
        Self {
            x: position.x,
            y: position.y,
        }
    }
}

/// Persisted desktop preferences.
///
/// `#[serde(default)]` lets older or newer stored documents load: missing fields take their
/// defaults and unknown fields are ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DesktopSettings {
    pub widget_visible: bool,
    pub widget_always_on_top: bool,
    pub widget_expanded: bool,
    pub widget_position: Option<WidgetPosition>,
    /// Show Windows notifications (the "Desktop notifications" switch).
    pub notifications_enabled: bool,
    /// Priorities, sound, voice, quiet hours and per-agent settings. Invalid stored values
    /// fall back to defaults without discarding the other desktop settings.
    #[serde(deserialize_with = "lenient_notifications")]
    pub notifications: NotificationPreferences,
    /// AI summaries and notification context. AI is off by default.
    #[serde(deserialize_with = "lenient_insights")]
    pub insights: InsightPreferences,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self {
            widget_visible: true,
            widget_always_on_top: true,
            widget_expanded: false,
            widget_position: None,
            notifications_enabled: true,
            notifications: NotificationPreferences::default(),
            insights: InsightPreferences::default(),
        }
    }
}

fn lenient_notifications<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<NotificationPreferences, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value::<NotificationPreferences>(value)
        .map(NotificationPreferences::sanitized)
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "stored notification preferences are invalid; using defaults");
            NotificationPreferences::default()
        }))
}

fn lenient_insights<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<InsightPreferences, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value::<InsightPreferences>(value)
        .map(InsightPreferences::sanitized)
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "stored AI preferences are invalid; using defaults");
            InsightPreferences::default()
        }))
}

impl DesktopSettings {
    /// Parses a stored document. Corrupt data falls back to defaults instead of blocking startup;
    /// the corrupt document is overwritten on the next change.
    fn from_stored(json: &str) -> Self {
        serde_json::from_str(json).unwrap_or_else(|error| {
            tracing::warn!(%error, "stored desktop settings are invalid; using defaults");
            Self::default()
        })
    }
}

/// Shared, thread-safe access to the desktop settings.
#[derive(Debug)]
pub struct SettingsStore {
    current: Mutex<DesktopSettings>,
    changed: Notify,
    /// Serializes writes so a slower, older write can never overwrite a newer one.
    write_lock: tokio::sync::Mutex<()>,
    database: Database,
}

impl SettingsStore {
    /// Loads the stored settings, or defaults if none are stored or they cannot be read.
    pub async fn load(database: Database) -> Self {
        let settings = match database.get_setting(SETTINGS_KEY).await {
            Ok(Some(json)) => DesktopSettings::from_stored(&json),
            Ok(None) => DesktopSettings::default(),
            Err(error) => {
                tracing::warn!(%error, "could not read desktop settings; using defaults");
                DesktopSettings::default()
            }
        };
        Self {
            current: Mutex::new(settings),
            changed: Notify::new(),
            write_lock: tokio::sync::Mutex::new(()),
            database,
        }
    }

    pub fn snapshot(&self) -> DesktopSettings {
        self.lock().clone()
    }

    /// Applies `change` and schedules a write if anything changed. Returns the new settings.
    pub fn update(&self, change: impl FnOnce(&mut DesktopSettings)) -> DesktopSettings {
        let mut current = self.lock();
        let before = current.clone();
        change(&mut current);
        if *current != before {
            // `notify_one` stores a permit if the writer is busy, so no change is lost.
            self.changed.notify_one();
        }
        current.clone()
    }

    /// Writes the current settings to the database.
    pub async fn flush(&self) -> Result<(), StorageError> {
        let _guard = self.write_lock.lock().await;
        let json = serde_json::to_string(&self.snapshot())
            .expect("DesktopSettings always serializes to JSON");
        self.database.set_setting(SETTINGS_KEY, &json).await
    }

    /// Background task: persists changes once they have been quiet for [`WRITE_DEBOUNCE`].
    /// Runs until the task is aborted at shutdown.
    pub async fn run_writer(&self) {
        loop {
            self.changed.notified().await;
            loop {
                tokio::select! {
                    () = tokio::time::sleep(WRITE_DEBOUNCE) => break,
                    () = self.changed.notified() => {}
                }
            }
            if let Err(error) = self.flush().await {
                tracing::warn!(%error, "could not save desktop settings");
            }
        }
    }

    fn lock(&self) -> MutexGuard<'_, DesktopSettings> {
        // The guarded data is plain values; a panic elsewhere cannot leave it inconsistent.
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn store() -> SettingsStore {
        let database = Database::open_in_memory().await.expect("open database");
        SettingsStore::load(database).await
    }

    #[test]
    fn missing_and_unknown_fields_are_tolerated() {
        let settings = DesktopSettings::from_stored(r#"{"widgetVisible":false,"futureField":1}"#);
        assert_eq!(
            settings,
            DesktopSettings {
                widget_visible: false,
                ..DesktopSettings::default()
            }
        );
    }

    #[test]
    fn insight_preferences_default_to_ai_off_and_tolerate_bad_values() {
        assert!(!DesktopSettings::default().insights.ai_enabled);
        let settings = DesktopSettings::from_stored(
            r#"{"widgetVisible":false,"insights":{"aiEnabled":true,"provider":"bogus"}}"#,
        );
        assert!(!settings.widget_visible);
        assert_eq!(settings.insights, InsightPreferences::default());
        let settings = DesktopSettings::from_stored(
            r#"{"insights":{"aiEnabled":true,"provider":"groq","requestsPerMinute":0}}"#,
        );
        assert!(settings.insights.ai_enabled);
        assert_eq!(settings.insights.requests_per_minute, 1);
    }

    #[test]
    fn invalid_notification_preferences_keep_the_other_settings() {
        let settings = DesktopSettings::from_stored(
            r#"{"widgetVisible":false,"notifications":{"toastMinPriority":"bogus"}}"#,
        );
        assert!(!settings.widget_visible);
        assert_eq!(settings.notifications, NotificationPreferences::default());
    }

    #[test]
    fn stored_notification_preferences_are_sanitized() {
        let settings = DesktopSettings::from_stored(
            r#"{"notifications":{"alertStyle":"voice","soundVolume":250,"voiceName":"  "}}"#,
        );
        assert_eq!(
            settings.notifications.alert_style,
            monarch_notify::AlertStyle::Voice
        );
        assert_eq!(settings.notifications.sound_volume, 100);
        assert_eq!(settings.notifications.voice_name, None);
    }

    #[test]
    fn corrupt_settings_fall_back_to_defaults() {
        assert_eq!(
            DesktopSettings::from_stored("not json"),
            DesktopSettings::default()
        );
    }

    #[test]
    fn serializes_with_camel_case_keys() {
        let json = serde_json::to_value(DesktopSettings::default()).expect("serialize");
        assert_eq!(json["widgetAlwaysOnTop"], true);
        assert_eq!(json["notificationsEnabled"], true);
        assert!(json["widgetPosition"].is_null());
    }

    #[tokio::test]
    async fn loads_defaults_from_an_empty_database() {
        assert_eq!(store().await.snapshot(), DesktopSettings::default());
    }

    #[tokio::test]
    async fn flushed_settings_survive_a_reload() {
        let store = store().await;
        store.update(|s| {
            s.widget_expanded = true;
            s.widget_position = Some(WidgetPosition { x: -1200, y: 40 });
        });
        store.flush().await.expect("flush");

        let reloaded = SettingsStore::load(store.database.clone()).await;
        assert_eq!(reloaded.snapshot(), store.snapshot());
        assert_eq!(
            reloaded.snapshot().widget_position,
            Some(WidgetPosition { x: -1200, y: 40 })
        );
    }

    // Real time rather than `start_paused`: paused time auto-advances while sqlx waits on its
    // SQLite worker thread, which would trip sqlx's internal timeouts.
    #[tokio::test]
    async fn writer_debounces_bursts_of_changes() {
        let store = std::sync::Arc::new(store().await);
        let writer = tokio::spawn({
            let store = std::sync::Arc::clone(&store);
            async move { store.run_writer().await }
        });

        // A drag: many position updates in quick succession (gaps far below the debounce).
        for x in 0..50 {
            store.update(|s| s.widget_position = Some(WidgetPosition { x, y: 0 }));
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(
            store.database.get_setting(SETTINGS_KEY).await.expect("get"),
            None,
            "nothing is written while changes keep arriving"
        );

        tokio::time::sleep(WRITE_DEBOUNCE * 3).await;
        let stored = store
            .database
            .get_setting(SETTINGS_KEY)
            .await
            .expect("get")
            .expect("written after the quiet period");
        assert_eq!(
            DesktopSettings::from_stored(&stored).widget_position,
            Some(WidgetPosition { x: 49, y: 0 })
        );
        writer.abort();
    }

    #[tokio::test]
    async fn unchanged_updates_do_not_schedule_a_write() {
        let store = store().await;
        store.update(|s| s.widget_visible = true); // already the default
        let pending = tokio::time::timeout(Duration::from_millis(50), store.changed.notified());
        assert!(pending.await.is_err(), "no change notification expected");
    }
}
