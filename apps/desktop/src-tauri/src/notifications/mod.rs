//! Desktop notifications, alert sounds and spoken announcements.
//!
//! The service subscribes to the event engine's bus. Each update goes through the
//! `monarch-notify` policy (priority, preferences, quiet hours, Windows state, deduplication);
//! what survives is stored in the notification history, shown as a Windows notification and
//! queued for audio. Clicking a notification opens the dashboard on that alert, which shows
//! the session it came from.
//!
//! Permission alerts never approve, deny or answer anything: they tell the user to respond in
//! the agent, which is the only place a prompt can be answered.

mod audio;
pub mod elevenlabs;
#[cfg_attr(windows, path = "platform_windows.rs")]
#[cfg_attr(not(windows), path = "platform_other.rs")]
pub(crate) mod platform;
mod sounds;

use std::path::Path;
use std::sync::Arc;

use chrono::Timelike as _;
use monarch_engine::{EngineHandle, EngineUpdate};
use monarch_notify::{
    AlertSound, Announcement, Dispatch, Environment, NotificationPreferences, Notifier, Priority,
    PushOutcome, SystemState, agent_label,
};
use monarch_storage::{Database, NewNotification, NotificationRecord, StorageError};
use serde::Serialize;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tokio::sync::broadcast::error::RecvError;

pub use audio::AudioQueue;
pub use platform::VoiceInfo;

use crate::insights::{self, ContextJob, ContextSender};
use crate::settings::SettingsStore;
use crate::windows;

/// Emitted to all windows whenever the notification history changes.
pub const NOTIFICATIONS_CHANGED_EVENT: &str = "notifications-changed";
/// Emitted to all windows when the ElevenLabs key or its last error changes.
pub const VOICE_STATUS_CHANGED_EVENT: &str = "voice-status-changed";
/// Emitted to all windows when the user clicks a Monarch notification.
pub const NOTIFICATION_ACTIVATED_EVENT: &str = "notification-activated";

/// Notifications kept in the history; older ones are pruned.
const HISTORY_LIMIT: u32 = 500;
/// Most notifications returned to the dashboard at once.
pub const LIST_LIMIT: u32 = 200;
/// Prune the history after this many inserts.
const PRUNE_EVERY: u32 = 25;

/// Application User Model ID used by Windows to attribute notifications. Installed builds
/// use the bundle identifier, which the installer assigns to the Start menu shortcut.
/// Development builds have no shortcut, so they borrow PowerShell's registered ID (the same
/// approach as Tauri's notification plugin); notifications then show PowerShell as the sender.
#[derive(Debug, Clone)]
pub struct AppId(pub String);

impl AppId {
    pub fn for_app<R: Runtime>(app: &AppHandle<R>) -> Self {
        if tauri::is_dev() {
            Self(platform::DEV_APP_ID.to_owned())
        } else {
            Self(app.config().identifier.clone())
        }
    }
}

/// Payload of [`NOTIFICATION_ACTIVATED_EVENT`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Activation {
    notification_id: i64,
}

/// Notification state reported by Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowsStatus {
    /// Notifications are on for Monarch and globally (Settings › System › Notifications).
    pub notifications_enabled: bool,
    /// Do not disturb / Focus Assist is limiting notifications.
    pub do_not_disturb: bool,
}

impl WindowsStatus {
    /// Toasts are always handed to Windows, which applies its own rules (a toast sent during
    /// Do not disturb still lands silently in the notification center). Monarch's own sounds
    /// and speech bypass those rules, so they play only when Windows would allow alerts.
    fn policy_state(self) -> SystemState {
        SystemState {
            toasts_allowed: platform::SUPPORTED,
            audio_allowed: platform::SUPPORTED
                && self.notifications_enabled
                && !self.do_not_disturb,
        }
    }
}

/// What the OS reports about notifications, for the settings screen.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemStatus {
    /// Windows notifications and audio are implemented on this platform.
    pub supported: bool,
    /// Windows notifications are on for Monarch.
    pub notifications_enabled: bool,
    /// Do not disturb / Focus Assist is on, so Monarch stays silent.
    pub do_not_disturb: bool,
}

/// The running notification service. Stopped at shutdown.
pub struct NotificationService {
    task: JoinHandle<()>,
    audio: Arc<AudioQueue>,
    cloud: Arc<elevenlabs::ElevenLabs>,
    app_id: AppId,
}

impl NotificationService {
    pub fn start<R: Runtime>(
        app: &AppHandle<R>,
        engine: &EngineHandle,
        database: Database,
        store: Arc<SettingsStore>,
        data_dir: &Path,
        context: ContextSender,
    ) -> Self {
        let app_id = AppId::for_app(app);
        let emitter = app.clone();
        let cloud = Arc::new(elevenlabs::ElevenLabs::new(
            data_dir,
            Box::new(elevenlabs::PlatformSecrets),
            Box::new(elevenlabs::PlatformTransport),
            Box::new(move || {
                if let Err(error) = emitter.emit(VOICE_STATUS_CHANGED_EVENT, ()) {
                    tracing::warn!(%error, "could not broadcast the voice status");
                }
            }),
        ));
        let audio = Arc::new(AudioQueue::start(Arc::clone(&store), Arc::clone(&cloud)));
        let mut updates = engine.bus().subscribe();
        let worker = Worker {
            app: app.clone(),
            database,
            store,
            audio: Arc::clone(&audio),
            app_id: app_id.clone(),
            notifier: Notifier::default(),
            inserted: 0,
            context,
        };
        let task = tauri::async_runtime::spawn(async move {
            let mut worker = worker;
            loop {
                match updates.recv().await {
                    Ok(update) => worker.handle(&update).await,
                    // Missed alerts are not replayed: announcing old events late is worse
                    // than skipping them. They remain visible in the activity timeline.
                    Err(RecvError::Lagged(missed)) => {
                        tracing::warn!(missed, "notification service fell behind; alerts skipped");
                    }
                    Err(RecvError::Closed) => break,
                }
            }
        });
        Self {
            task,
            audio,
            cloud,
            app_id,
        }
    }

    pub fn cloud(&self) -> &Arc<elevenlabs::ElevenLabs> {
        &self.cloud
    }

    pub fn app_id(&self) -> &AppId {
        &self.app_id
    }

    pub fn audio(&self) -> &AudioQueue {
        &self.audio
    }

    pub fn stop(&self) {
        self.task.abort();
        self.audio.shutdown();
    }
}

struct Worker<R: Runtime> {
    app: AppHandle<R>,
    database: Database,
    store: Arc<SettingsStore>,
    audio: Arc<AudioQueue>,
    app_id: AppId,
    notifier: Notifier,
    inserted: u32,
    /// Adds observed (and optionally AI) context after the alert went out.
    context: ContextSender,
}

impl<R: Runtime> Worker<R> {
    async fn handle(&mut self, update: &EngineUpdate) {
        if !matches!(update, EngineUpdate::Event { .. }) {
            return;
        }
        let settings = self.store.snapshot();
        let env = Environment {
            local_minute: local_minute(),
            system: platform::windows_status(&self.app_id.0).policy_state(),
            toasts_enabled: settings.notifications_enabled,
            fresh: true,
        };
        let Some(dispatch) =
            self.notifier
                .evaluate(update, &settings.notifications, &env, now_ms())
        else {
            return;
        };
        let record = match self.record(&dispatch).await {
            Ok(Some(record)) => record,
            // Already notified for this event (for example after a restart).
            Ok(None) => return,
            Err(error) => {
                tracing::warn!(%error, "could not store a notification");
                return;
            }
        };
        tracing::debug!(
            id = record.id,
            category = dispatch.alert.category.as_str(),
            priority = dispatch.decision.priority.as_str(),
            toast = dispatch.decision.toast,
            sound = dispatch.decision.sound,
            speak = dispatch.decision.speak,
            "notification"
        );
        emit_changed(&self.app);

        if dispatch.decision.toast {
            self.show_toast(&record, dispatch.decision.priority);
        }
        if dispatch.decision.sound || dispatch.decision.speak {
            let outcome = self.audio.enqueue(Announcement {
                priority: dispatch.decision.priority,
                sound: dispatch.decision.sound.then(|| {
                    AlertSound::for_alert(dispatch.alert.category, dispatch.decision.priority)
                }),
                speech: dispatch
                    .decision
                    .speak
                    .then(|| dispatch.alert.speech.clone()),
                enqueued_at_ms: now_ms(),
            });
            if outcome == PushOutcome::Dropped {
                tracing::debug!("announcement queue full; alert not announced");
            }
        }
        // Last, so context can never delay the alert itself.
        if insights::wants_context(dispatch.alert.category) {
            self.context.submit(ContextJob {
                notification_id: record.id,
                agent: record.agent,
                session_id: record.session_id.clone(),
                event_seq: record.event_seq,
                title: record.title.clone(),
            });
        }
    }

    async fn record(
        &mut self,
        dispatch: &Dispatch,
    ) -> Result<Option<NotificationRecord>, StorageError> {
        let alert = &dispatch.alert;
        let record = self
            .database
            .insert_notification(&NewNotification {
                agent: alert.agent,
                session_id: alert.session_id.clone(),
                event_seq: alert.event_seq,
                category: alert.category.as_str().to_owned(),
                priority: dispatch.decision.priority.as_str().to_owned(),
                title: alert.title.clone(),
                body: alert.body.clone(),
                workspace: alert.workspace.clone(),
                created_at_ms: now_ms(),
            })
            .await?;
        if record.is_some() {
            self.inserted = self.inserted.wrapping_add(1);
            if self.inserted.is_multiple_of(PRUNE_EVERY) {
                self.database.prune_notifications(HISTORY_LIMIT).await?;
            }
        }
        Ok(record)
    }

    fn show_toast(&self, record: &NotificationRecord, priority: Priority) {
        let xml = toast_xml(
            &record.title,
            &record.body,
            agent_label(record.agent),
            priority == Priority::Critical,
        );
        let app = self.app.clone();
        let id = record.id;
        let result =
            platform::show_toast(&self.app_id.0, &xml, Box::new(move || activate(&app, id)));
        if let Err(error) = result {
            tracing::warn!(%error, "could not show a Windows notification");
        }
    }
}

/// Handles a click on a notification: marks it read and opens the dashboard on it.
fn activate<R: Runtime>(app: &AppHandle<R>, notification_id: i64) {
    windows::show_dashboard(app);
    if let Err(error) = app.emit(NOTIFICATION_ACTIVATED_EVENT, Activation { notification_id }) {
        tracing::warn!(%error, "could not open the notification");
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let database = app.state::<Database>();
        match database
            .set_notification_read(notification_id, true, now_ms())
            .await
        {
            Ok(_) => emit_changed(&app),
            Err(error) => tracing::warn!(%error, "could not mark the notification read"),
        }
    });
}

pub fn emit_changed<R: Runtime>(app: &AppHandle<R>) {
    if let Err(error) = app.emit(NOTIFICATIONS_CHANGED_EVENT, ()) {
        tracing::warn!(%error, "could not broadcast the notification change");
    }
}

pub fn system_status(app_id: &AppId) -> SystemStatus {
    let status = platform::windows_status(&app_id.0);
    SystemStatus {
        supported: platform::SUPPORTED,
        notifications_enabled: status.notifications_enabled,
        do_not_disturb: status.do_not_disturb,
    }
}

/// Installed voices, for the voice picker. Blocking; call from a blocking task.
pub fn voices() -> Vec<VoiceInfo> {
    platform::voices()
}

/// Plays the alert sound for `priority` (critical: the permission sound) and, if voice is selected, a sample announcement, using the
/// current preferences. Quiet hours and Focus Assist are ignored: the user asked for it.
pub fn test_announcement(audio: &AudioQueue, prefs: &NotificationPreferences, priority: Priority) {
    let speech = match prefs.alert_style {
        monarch_notify::AlertStyle::Voice => Some(match priority {
            Priority::Critical => "Claude Code requires your attention.",
            Priority::High => "Claude Code has completed its task.",
            Priority::Normal | Priority::Low => "Claude Code has started.",
        }),
        monarch_notify::AlertStyle::Sound | monarch_notify::AlertStyle::Silent => None,
    };
    audio.enqueue(Announcement {
        priority,
        sound: Some(match priority {
            Priority::Critical => AlertSound::Permission,
            Priority::High => AlertSound::Important,
            Priority::Normal | Priority::Low => AlertSound::Notification,
        }),
        speech: speech.map(str::to_owned),
        enqueued_at_ms: now_ms(),
    });
}

/// Toast XML. All text is escaped; `long` keeps critical alerts on screen for ~25 s.
/// Windows' own notification sound is muted because Monarch plays its chime itself, so the
/// volume, sound-only and silent settings apply.
fn toast_xml(title: &str, body: &str, attribution: &str, long: bool) -> String {
    let duration = if long { "long" } else { "short" };
    format!(
        "<toast activationType=\"foreground\" duration=\"{duration}\">\
         <visual><binding template=\"ToastGeneric\">\
         <text>{}</text><text>{}</text><text placement=\"attribution\">{}</text>\
         </binding></visual><audio silent=\"true\"/></toast>",
        escape_xml(title),
        escape_xml(body),
        escape_xml(attribution),
    )
}

fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // XML 1.0 forbids most control characters even when escaped.
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn local_minute() -> u16 {
    let now = chrono::Local::now();
    // hour < 24 and minute < 60, so this always fits.
    u16::try_from(now.hour() * 60 + now.minute()).unwrap_or(0)
}

pub fn now_ms() -> i64 {
    let elapsed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toast_text_is_escaped() {
        let xml = toast_xml(
            "Build <failed> & \"stopped\"",
            "it's\nfine\u{1}",
            "Claude Code",
            true,
        );
        assert!(xml.contains("<text>Build &lt;failed&gt; &amp; &quot;stopped&quot;</text>"));
        assert!(xml.contains("<text>it&apos;s fine </text>"));
        assert!(xml.contains("duration=\"long\""));
        assert!(xml.contains("<audio silent=\"true\"/>"));
        assert!(!xml.contains("<failed>"));
    }

    #[test]
    fn short_toasts_for_non_critical_alerts() {
        assert!(toast_xml("a", "b", "c", false).contains("duration=\"short\""));
    }

    #[test]
    fn sounds_follow_windows_notification_settings() {
        let state = |notifications_enabled, do_not_disturb| {
            WindowsStatus {
                notifications_enabled,
                do_not_disturb,
            }
            .policy_state()
        };
        let supported = platform::SUPPORTED;
        assert_eq!(state(true, false).audio_allowed, supported);
        assert!(
            !state(true, true).audio_allowed,
            "Do not disturb is respected"
        );
        assert!(
            !state(false, false).audio_allowed,
            "notifications turned off"
        );
        // Windows itself decides how toasts are shown in every state.
        assert_eq!(state(false, true).toasts_allowed, supported);
    }

    #[test]
    fn local_minute_is_within_a_day() {
        assert!(local_minute() < monarch_notify::MINUTES_PER_DAY);
    }
}
