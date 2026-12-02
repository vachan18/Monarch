//! User notification preferences, persisted as part of the desktop settings document.
//!
//! Every field has a default and unknown fields are ignored, so stored preferences survive
//! upgrades and downgrades. [`NotificationPreferences::sanitized`] clamps values that came from
//! the UI or from disk before they are used.

use std::collections::BTreeMap;

use monarch_events::AgentKind;
use serde::{Deserialize, Serialize};

use crate::model::{Category, Priority};

pub const MINUTES_PER_DAY: u16 = 24 * 60;
pub const MIN_VOICE_RATE: u16 = 50;
pub const MAX_VOICE_RATE: u16 = 200;
pub const MAX_VOLUME: u8 = 100;
/// Longest accepted voice name, in bytes.
pub const MAX_VOICE_NAME_LEN: usize = 256;
/// ElevenLabs voice used unless the user picks another: "Bunty – Smart Friendly Assistant".
pub const DEFAULT_ELEVENLABS_VOICE_ID: &str = "ibbx9zDYGvLgtYzRbqqG";
/// Longest accepted ElevenLabs voice ID.
pub const MAX_ELEVENLABS_VOICE_ID_LEN: usize = 64;

/// Which speech engine reads announcements aloud.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceProvider {
    /// ElevenLabs cloud voices (needs the user's API key). Falls back to `Windows` whenever
    /// ElevenLabs cannot be used.
    #[default]
    ElevenLabs,
    /// Installed Windows voices; fully local.
    Windows,
}

/// Whether `id` looks like an ElevenLabs voice ID (ASCII letters and digits only), so it is
/// safe to place in a request path.
#[must_use]
pub fn is_valid_elevenlabs_voice_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ELEVENLABS_VOICE_ID_LEN
        && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// How alerts are made audible.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertStyle {
    /// A chime followed by a spoken announcement.
    Voice,
    /// A chime only.
    #[default]
    Sound,
    /// No audio; desktop notifications and history only.
    Silent,
}

/// A daily window in local time during which alerts do not interrupt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct QuietHours {
    pub enabled: bool,
    /// Minutes after local midnight, `0..1440`.
    pub start_minute: u16,
    /// Minutes after local midnight, `0..1440`. A window may wrap past midnight.
    pub end_minute: u16,
    /// Let critical alerts (permission requests, agent errors) through.
    pub allow_critical: bool,
}

impl Default for QuietHours {
    fn default() -> Self {
        Self {
            enabled: false,
            start_minute: 22 * 60,
            end_minute: 7 * 60,
            allow_critical: true,
        }
    }
}

impl QuietHours {
    /// Whether `minute` (after local midnight) falls inside an enabled window. Equal start and
    /// end times form an empty window.
    #[must_use]
    pub fn contains(&self, minute: u16) -> bool {
        if !self.enabled || self.start_minute == self.end_minute {
            return false;
        }
        if self.start_minute < self.end_minute {
            (self.start_minute..self.end_minute).contains(&minute)
        } else {
            minute >= self.start_minute || minute < self.end_minute
        }
    }
}

/// Per-agent settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AgentPreferences {
    /// When off, the agent's events never raise notifications.
    pub enabled: bool,
    /// Alerts from this agent below this priority are ignored.
    pub min_priority: Priority,
}

impl Default for AgentPreferences {
    fn default() -> Self {
        Self {
            enabled: true,
            min_priority: Priority::Low,
        }
    }
}

/// Per-agent settings. A struct rather than a map, so a stored document written by a newer
/// version with more agents still loads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AgentPreferenceSet {
    pub claude_code: AgentPreferences,
    pub antigravity: AgentPreferences,
    pub vscode: AgentPreferences,
}

impl AgentPreferenceSet {
    #[must_use]
    pub const fn get(&self, agent: AgentKind) -> AgentPreferences {
        match agent {
            AgentKind::ClaudeCode => self.claude_code,
            AgentKind::Antigravity => self.antigravity,
            AgentKind::Vscode => self.vscode,
        }
    }
}

/// Everything the user can configure about notifications, sounds and voice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NotificationPreferences {
    /// Lowest priority shown as a Windows notification.
    pub toast_min_priority: Priority,
    /// Lowest priority kept in the notification history.
    pub history_min_priority: Priority,
    pub alert_style: AlertStyle,
    /// Lowest priority that plays a chime.
    pub sound_min_priority: Priority,
    /// Chime volume, `0..=100`.
    pub sound_volume: u8,
    /// Lowest priority that is spoken (when `alert_style` is `voice`).
    pub voice_min_priority: Priority,
    pub voice_provider: VoiceProvider,
    /// ElevenLabs voice ID used when `voice_provider` is `eleven_labs`.
    pub elevenlabs_voice_id: String,
    /// Display name of an installed Windows voice; `None` uses the system default. Also used
    /// when ElevenLabs is unavailable.
    pub voice_name: Option<String>,
    /// Speech volume, `0..=100`.
    pub voice_volume: u8,
    /// Speaking rate in percent of normal speed, `50..=200`.
    pub voice_rate: u16,
    pub quiet_hours: QuietHours,
    pub agents: AgentPreferenceSet,
    /// Priority overrides keyed by category wire name. Unknown keys are dropped on sanitize.
    pub priorities: BTreeMap<String, Priority>,
}

impl Default for NotificationPreferences {
    fn default() -> Self {
        Self {
            toast_min_priority: Priority::High,
            history_min_priority: Priority::High,
            alert_style: AlertStyle::Sound,
            sound_min_priority: Priority::High,
            sound_volume: 70,
            voice_min_priority: Priority::High,
            voice_provider: VoiceProvider::default(),
            elevenlabs_voice_id: DEFAULT_ELEVENLABS_VOICE_ID.to_owned(),
            voice_name: None,
            voice_volume: 80,
            voice_rate: 100,
            quiet_hours: QuietHours::default(),
            agents: AgentPreferenceSet::default(),
            priorities: BTreeMap::new(),
        }
    }
}

impl NotificationPreferences {
    /// The effective priority of `category`: the user's override or the built-in default.
    #[must_use]
    pub fn priority_for(&self, category: Category) -> Priority {
        self.priorities
            .get(category.as_str())
            .copied()
            .unwrap_or_else(|| category.default_priority())
    }

    /// Returns a copy with every value in its valid range: volumes and rate clamped, quiet
    /// hours inside one day, a blank or invalid voice name cleared, unknown category keys and
    /// overrides equal to the default removed.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        self.sound_volume = self.sound_volume.min(MAX_VOLUME);
        self.voice_volume = self.voice_volume.min(MAX_VOLUME);
        self.voice_rate = self.voice_rate.clamp(MIN_VOICE_RATE, MAX_VOICE_RATE);
        self.quiet_hours.start_minute %= MINUTES_PER_DAY;
        self.quiet_hours.end_minute %= MINUTES_PER_DAY;
        let voice_id = self.elevenlabs_voice_id.trim();
        self.elevenlabs_voice_id = if is_valid_elevenlabs_voice_id(voice_id) {
            voice_id.to_owned()
        } else {
            DEFAULT_ELEVENLABS_VOICE_ID.to_owned()
        };
        self.voice_name = self.voice_name.and_then(|name| {
            let name = name.trim();
            let valid = !name.is_empty()
                && name.len() <= MAX_VOICE_NAME_LEN
                && !name.chars().any(char::is_control);
            valid.then(|| name.to_owned())
        });
        self.priorities.retain(|key, priority| {
            Category::from_wire(key).is_some_and(|c| c.default_priority() != *priority)
        });
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_hours_handle_windows_within_a_day_and_across_midnight() {
        let overnight = QuietHours {
            enabled: true,
            start_minute: 22 * 60,
            end_minute: 7 * 60,
            allow_critical: true,
        };
        assert!(overnight.contains(23 * 60));
        assert!(overnight.contains(0));
        assert!(overnight.contains(7 * 60 - 1));
        assert!(!overnight.contains(7 * 60));
        assert!(!overnight.contains(12 * 60));

        let lunch = QuietHours {
            start_minute: 12 * 60,
            end_minute: 13 * 60,
            ..overnight
        };
        assert!(lunch.contains(12 * 60 + 30));
        assert!(!lunch.contains(13 * 60));
        assert!(!lunch.contains(11 * 60));

        let empty = QuietHours {
            start_minute: 600,
            end_minute: 600,
            ..overnight
        };
        assert!(!empty.contains(600));
        let disabled = QuietHours {
            enabled: false,
            ..overnight
        };
        assert!(!disabled.contains(23 * 60));
    }

    #[test]
    fn missing_fields_take_defaults_and_unknown_fields_are_ignored() {
        let prefs: NotificationPreferences = serde_json::from_str(
            r#"{"alertStyle":"voice","agents":{"vscode":{"enabled":false},"futureAgent":{}},"later":1}"#,
        )
        .expect("parse");
        assert_eq!(prefs.alert_style, AlertStyle::Voice);
        assert!(!prefs.agents.vscode.enabled);
        assert_eq!(prefs.agents.vscode.min_priority, Priority::Low);
        assert!(prefs.agents.claude_code.enabled);
        assert_eq!(prefs.toast_min_priority, Priority::High);
    }

    #[test]
    fn serializes_with_camel_case_keys() {
        let json = serde_json::to_value(NotificationPreferences::default()).expect("serialize");
        assert_eq!(json["toastMinPriority"], "high");
        assert_eq!(json["alertStyle"], "sound");
        assert_eq!(json["quietHours"]["startMinute"], 1320);
        assert_eq!(json["agents"]["claudeCode"]["minPriority"], "low");
        assert!(json["voiceName"].is_null());
    }

    #[test]
    fn elevenlabs_defaults_to_the_bunty_voice_and_rejects_unsafe_ids() {
        let prefs = NotificationPreferences::default();
        assert_eq!(prefs.voice_provider, VoiceProvider::ElevenLabs);
        assert_eq!(prefs.elevenlabs_voice_id, "ibbx9zDYGvLgtYzRbqqG");
        let json = serde_json::to_value(&prefs).expect("serialize");
        assert_eq!(json["voiceProvider"], "eleven_labs");
        assert_eq!(json["elevenlabsVoiceId"], "ibbx9zDYGvLgtYzRbqqG");

        let custom = NotificationPreferences {
            elevenlabs_voice_id: "  21m00Tcm4TlvDq8ikWAM ".into(),
            ..NotificationPreferences::default()
        }
        .sanitized();
        assert_eq!(custom.elevenlabs_voice_id, "21m00Tcm4TlvDq8ikWAM");
        for bad in ["", "../v1/user", "abc?x=1", "a b", &"a".repeat(65)] {
            let prefs = NotificationPreferences {
                elevenlabs_voice_id: bad.to_owned(),
                ..NotificationPreferences::default()
            }
            .sanitized();
            assert_eq!(
                prefs.elevenlabs_voice_id, DEFAULT_ELEVENLABS_VOICE_ID,
                "{bad:?}"
            );
        }
    }

    #[test]
    fn sanitize_clamps_and_cleans() {
        let mut priorities = BTreeMap::new();
        priorities.insert("task_completed".to_owned(), Priority::Critical);
        priorities.insert("tests_failed".to_owned(), Priority::High); // equals the default
        priorities.insert("bogus".to_owned(), Priority::Low);
        let prefs = NotificationPreferences {
            sound_volume: 250,
            voice_volume: 101,
            voice_rate: 10,
            voice_name: Some("  Microsoft Zira  ".into()),
            quiet_hours: QuietHours {
                start_minute: 1500,
                end_minute: 1440,
                ..QuietHours::default()
            },
            priorities,
            ..NotificationPreferences::default()
        }
        .sanitized();
        assert_eq!(prefs.sound_volume, 100);
        assert_eq!(prefs.voice_volume, 100);
        assert_eq!(prefs.voice_rate, MIN_VOICE_RATE);
        assert_eq!(prefs.voice_name.as_deref(), Some("Microsoft Zira"));
        assert_eq!(prefs.quiet_hours.start_minute, 60);
        assert_eq!(prefs.quiet_hours.end_minute, 0);
        assert_eq!(prefs.priorities.len(), 1);
        assert_eq!(
            prefs.priority_for(Category::TaskCompleted),
            Priority::Critical
        );
        assert_eq!(prefs.priority_for(Category::TestsFailed), Priority::High);

        for bad in ["   ", "a\u{0}b", &"x".repeat(MAX_VOICE_NAME_LEN + 1)] {
            let prefs = NotificationPreferences {
                voice_name: Some(bad.to_owned()),
                ..NotificationPreferences::default()
            }
            .sanitized();
            assert_eq!(prefs.voice_name, None, "{bad:?}");
        }
        assert_eq!(
            NotificationPreferences {
                voice_rate: 999,
                ..NotificationPreferences::default()
            }
            .sanitized()
            .voice_rate,
            MAX_VOICE_RATE
        );
    }
}
