//! Which alert sound plays for an alert.

use serde::{Deserialize, Serialize};

use crate::model::{Category, Priority};

/// The recorded alert sounds shipped with the desktop app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertSound {
    /// An agent is waiting for the user's approval or answer.
    Permission,
    /// High and critical alerts: finished tasks, failed builds and tests, agent errors.
    Important,
    /// Normal and low alerts.
    Notification,
}

impl AlertSound {
    /// Permission prompts have their own sound whatever priority the user gave them; other
    /// alerts sound by priority.
    #[must_use]
    pub fn for_alert(category: Category, priority: Priority) -> Self {
        if category == Category::PermissionRequired {
            Self::Permission
        } else if priority >= Priority::High {
            Self::Important
        } else {
            Self::Notification
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_prompts_use_their_own_sound() {
        for priority in Priority::ALL {
            assert_eq!(
                AlertSound::for_alert(Category::PermissionRequired, priority),
                AlertSound::Permission
            );
        }
    }

    #[test]
    fn other_alerts_sound_by_priority() {
        assert_eq!(
            AlertSound::for_alert(Category::AgentError, Priority::Critical),
            AlertSound::Important
        );
        assert_eq!(
            AlertSound::for_alert(Category::TaskCompleted, Priority::High),
            AlertSound::Important
        );
        assert_eq!(
            AlertSound::for_alert(Category::ToolCompleted, Priority::Normal),
            AlertSound::Notification
        );
        assert_eq!(
            AlertSound::for_alert(Category::FileActivity, Priority::Low),
            AlertSound::Notification
        );
    }
}
