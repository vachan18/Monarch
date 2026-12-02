//! Decides how an alert is delivered, from its priority, the user's preferences, the local
//! time and what Windows currently allows.

use monarch_events::AgentKind;

use crate::model::{Category, Priority};
use crate::preferences::{AlertStyle, NotificationPreferences};

/// What the operating system currently allows. On platforms without notification support
/// both are `false`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemState {
    /// Windows notifications are enabled for Monarch (Settings › System › Notifications).
    pub toasts_allowed: bool,
    /// Monarch may make sound: notifications are enabled for it and Do not disturb / Focus
    /// Assist is off.
    pub audio_allowed: bool,
}

/// Inputs that change over time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Environment {
    /// Minutes after local midnight.
    pub local_minute: u16,
    pub system: SystemState,
    /// The desktop "Desktop notifications" switch.
    pub toasts_enabled: bool,
    /// The alert describes something that just happened. Old events (for example buffered
    /// while Monarch was closed) are recorded but never interrupt.
    pub fresh: bool,
}

/// How one alert is delivered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decision {
    pub priority: Priority,
    /// Keep it in the notification history. Always true when anything below is true, so
    /// every shown or announced alert can be found again.
    pub record: bool,
    /// Show a Windows notification.
    pub toast: bool,
    /// Play a chime.
    pub sound: bool,
    /// Speak the announcement.
    pub speak: bool,
}

impl Decision {
    /// Whether the alert interrupts the user (notification, sound or speech).
    #[must_use]
    pub const fn interrupts(&self) -> bool {
        self.toast || self.sound || self.speak
    }
}

/// Returns `None` when the alert is ignored entirely.
#[must_use]
pub fn decide(
    category: Category,
    agent: AgentKind,
    prefs: &NotificationPreferences,
    env: &Environment,
) -> Option<Decision> {
    let agent_prefs = prefs.agents.get(agent);
    if !agent_prefs.enabled {
        return None;
    }
    let priority = prefs.priority_for(category);
    if priority < agent_prefs.min_priority {
        return None;
    }

    let quiet = prefs.quiet_hours.contains(env.local_minute)
        && !(priority == Priority::Critical && prefs.quiet_hours.allow_critical);
    let may_interrupt = env.fresh && !quiet;

    let toast = may_interrupt
        && env.toasts_enabled
        && env.system.toasts_allowed
        && priority >= prefs.toast_min_priority;
    let audio =
        may_interrupt && env.system.audio_allowed && prefs.alert_style != AlertStyle::Silent;
    let sound = audio && priority >= prefs.sound_min_priority;
    let speak =
        audio && prefs.alert_style == AlertStyle::Voice && priority >= prefs.voice_min_priority;

    let decision = Decision {
        priority,
        record: priority >= prefs.history_min_priority || toast || sound || speak,
        toast,
        sound,
        speak,
    };
    decision.record.then_some(decision)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::{AgentPreferences, QuietHours};

    const NOON: u16 = 12 * 60;
    const MIDNIGHT: u16 = 0;

    fn env() -> Environment {
        Environment {
            local_minute: NOON,
            system: SystemState {
                toasts_allowed: true,
                audio_allowed: true,
            },
            toasts_enabled: true,
            fresh: true,
        }
    }

    fn voice() -> NotificationPreferences {
        NotificationPreferences {
            alert_style: AlertStyle::Voice,
            ..NotificationPreferences::default()
        }
    }

    fn quiet() -> NotificationPreferences {
        NotificationPreferences {
            quiet_hours: QuietHours {
                enabled: true,
                ..QuietHours::default()
            },
            ..voice()
        }
    }

    const CLAUDE: AgentKind = AgentKind::ClaudeCode;

    #[test]
    fn defaults_alert_on_high_and_critical_only() {
        let prefs = NotificationPreferences::default();
        assert_eq!(decide(Category::FileActivity, CLAUDE, &prefs, &env()), None);
        assert_eq!(
            decide(Category::ToolCompleted, CLAUDE, &prefs, &env()),
            None
        );
        let task = decide(Category::TaskCompleted, CLAUDE, &prefs, &env()).expect("alert");
        assert_eq!(
            task,
            Decision {
                priority: Priority::High,
                record: true,
                toast: true,
                sound: true,
                speak: false, // voice is opt-in
            }
        );
        let permission =
            decide(Category::PermissionRequired, CLAUDE, &prefs, &env()).expect("alert");
        assert_eq!(permission.priority, Priority::Critical);
        assert!(permission.toast && permission.sound);
    }

    #[test]
    fn voice_speaks_only_when_selected() {
        let decision = decide(Category::BuildFailed, CLAUDE, &voice(), &env()).expect("alert");
        assert!(decision.sound && decision.speak);

        let sound_only = NotificationPreferences {
            alert_style: AlertStyle::Sound,
            ..voice()
        };
        let decision = decide(Category::BuildFailed, CLAUDE, &sound_only, &env()).expect("alert");
        assert!(decision.sound && !decision.speak);

        let silent = NotificationPreferences {
            alert_style: AlertStyle::Silent,
            ..voice()
        };
        let decision = decide(Category::BuildFailed, CLAUDE, &silent, &env()).expect("alert");
        assert!(decision.toast && !decision.sound && !decision.speak);
    }

    #[test]
    fn quiet_hours_silence_everything_but_allowed_critical_alerts() {
        let night = Environment {
            local_minute: MIDNIGHT,
            ..env()
        };
        let task = decide(Category::TaskCompleted, CLAUDE, &quiet(), &night).expect("recorded");
        assert!(task.record && !task.interrupts());

        let permission =
            decide(Category::PermissionRequired, CLAUDE, &quiet(), &night).expect("alert");
        assert!(permission.toast && permission.sound && permission.speak);

        let strict = NotificationPreferences {
            quiet_hours: QuietHours {
                allow_critical: false,
                ..quiet().quiet_hours
            },
            ..quiet()
        };
        let permission =
            decide(Category::PermissionRequired, CLAUDE, &strict, &night).expect("recorded");
        assert!(!permission.interrupts());

        // Outside the window everything is normal.
        assert!(
            decide(Category::TaskCompleted, CLAUDE, &quiet(), &env())
                .expect("alert")
                .interrupts()
        );
    }

    #[test]
    fn windows_settings_are_respected() {
        let focus_assist = Environment {
            system: SystemState {
                toasts_allowed: true,
                audio_allowed: false,
            },
            ..env()
        };
        let d = decide(
            Category::PermissionRequired,
            CLAUDE,
            &voice(),
            &focus_assist,
        )
        .expect("alert");
        assert!(d.toast && !d.sound && !d.speak);

        let disabled = Environment {
            system: SystemState {
                toasts_allowed: false,
                audio_allowed: false,
            },
            ..env()
        };
        let d = decide(Category::PermissionRequired, CLAUDE, &voice(), &disabled)
            .expect("still recorded");
        assert!(d.record && !d.interrupts());

        let switched_off = Environment {
            toasts_enabled: false,
            ..env()
        };
        let d = decide(Category::TaskCompleted, CLAUDE, &voice(), &switched_off).expect("alert");
        assert!(!d.toast && d.sound && d.speak);
    }

    #[test]
    fn stale_events_are_recorded_without_interrupting() {
        let stale = Environment {
            fresh: false,
            ..env()
        };
        let d = decide(Category::PermissionRequired, CLAUDE, &voice(), &stale).expect("recorded");
        assert!(d.record && !d.interrupts());
    }

    #[test]
    fn per_agent_settings_and_priority_overrides_apply() {
        let mut prefs = voice();
        prefs.agents.vscode = AgentPreferences {
            enabled: false,
            ..AgentPreferences::default()
        };
        assert_eq!(
            decide(Category::TaskCompleted, AgentKind::Vscode, &prefs, &env()),
            None
        );
        prefs.agents.antigravity.min_priority = Priority::Critical;
        assert_eq!(
            decide(
                Category::TaskCompleted,
                AgentKind::Antigravity,
                &prefs,
                &env()
            ),
            None
        );
        assert!(decide(Category::AgentError, AgentKind::Antigravity, &prefs, &env()).is_some());

        prefs
            .priorities
            .insert("tool_completed".into(), Priority::High);
        let d = decide(Category::ToolCompleted, CLAUDE, &prefs, &env()).expect("raised");
        assert_eq!(d.priority, Priority::High);
        assert!(d.toast && d.speak);
    }

    #[test]
    fn history_threshold_is_independent_of_interruptions() {
        let prefs = NotificationPreferences {
            history_min_priority: Priority::Normal,
            ..NotificationPreferences::default()
        };
        let d = decide(Category::AgentStarted, CLAUDE, &prefs, &env()).expect("recorded");
        assert!(d.record && !d.interrupts());

        // An alert shown as a notification is always recorded, whatever the history setting.
        let prefs = NotificationPreferences {
            history_min_priority: Priority::Critical,
            ..NotificationPreferences::default()
        };
        let d = decide(Category::TaskCompleted, CLAUDE, &prefs, &env()).expect("alert");
        assert!(d.record && d.toast);
    }
}
