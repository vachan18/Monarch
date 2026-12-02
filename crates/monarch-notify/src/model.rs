//! Notification priorities and categories.

use serde::{Deserialize, Serialize};

/// How strongly an alert may interrupt the user. Ordered: `Low < Normal < High < Critical`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    /// Routine activity such as a saved file or a tool starting.
    Low,
    /// Worth knowing, such as an agent starting or a tool finishing.
    Normal,
    /// Needs a look soon: a finished task or a failed build or test run.
    High,
    /// Blocks the agent until the user acts, or an important agent error.
    Critical,
}

impl Priority {
    pub const ALL: [Self; 4] = [Self::Low, Self::Normal, Self::High, Self::Critical];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Normal => "normal",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }

    #[must_use]
    pub fn from_wire(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == value)
    }
}

/// What an alert is about. Each category has a default [`Priority`] the user can override.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    /// A file was saved or similar informational activity (`activity_noted`).
    FileActivity,
    /// The agent started a tool or other unit of work.
    ToolActivity,
    /// An agent session started.
    AgentStarted,
    /// A tool finished without a reported failure.
    ToolCompleted,
    /// A tool reported a failure.
    ToolFailed,
    /// An agent session ended.
    SessionEnded,
    /// A build finished successfully or with an unknown result.
    BuildCompleted,
    /// A build failed.
    BuildFailed,
    /// A test run finished successfully or with an unknown result.
    TestsCompleted,
    /// A test run failed.
    TestsFailed,
    /// The agent finished its task.
    TaskCompleted,
    /// The agent is blocked until the user approves an action or answers a question.
    PermissionRequired,
    /// The agent stopped with an error.
    AgentError,
}

impl Category {
    pub const ALL: [Self; 13] = [
        Self::FileActivity,
        Self::ToolActivity,
        Self::AgentStarted,
        Self::ToolCompleted,
        Self::ToolFailed,
        Self::SessionEnded,
        Self::BuildCompleted,
        Self::BuildFailed,
        Self::TestsCompleted,
        Self::TestsFailed,
        Self::TaskCompleted,
        Self::PermissionRequired,
        Self::AgentError,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FileActivity => "file_activity",
            Self::ToolActivity => "tool_activity",
            Self::AgentStarted => "agent_started",
            Self::ToolCompleted => "tool_completed",
            Self::ToolFailed => "tool_failed",
            Self::SessionEnded => "session_ended",
            Self::BuildCompleted => "build_completed",
            Self::BuildFailed => "build_failed",
            Self::TestsCompleted => "tests_completed",
            Self::TestsFailed => "tests_failed",
            Self::TaskCompleted => "task_completed",
            Self::PermissionRequired => "permission_required",
            Self::AgentError => "agent_error",
        }
    }

    #[must_use]
    pub fn from_wire(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.as_str() == value)
    }

    /// The built-in priority, used unless the user overrides it.
    #[must_use]
    pub const fn default_priority(self) -> Priority {
        match self {
            Self::FileActivity | Self::ToolActivity | Self::SessionEnded => Priority::Low,
            Self::AgentStarted
            | Self::ToolCompleted
            | Self::ToolFailed
            | Self::BuildCompleted
            | Self::TestsCompleted => Priority::Normal,
            Self::TaskCompleted | Self::BuildFailed | Self::TestsFailed => Priority::High,
            Self::PermissionRequired | Self::AgentError => Priority::Critical,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priorities_are_ordered() {
        assert!(Priority::Low < Priority::Normal);
        assert!(Priority::Normal < Priority::High);
        assert!(Priority::High < Priority::Critical);
    }

    #[test]
    fn wire_names_round_trip_and_match_serde() {
        for priority in Priority::ALL {
            assert_eq!(Priority::from_wire(priority.as_str()), Some(priority));
            assert_eq!(
                serde_json::to_value(priority).expect("serialize"),
                priority.as_str()
            );
        }
        for category in Category::ALL {
            assert_eq!(Category::from_wire(category.as_str()), Some(category));
            assert_eq!(
                serde_json::to_value(category).expect("serialize"),
                category.as_str()
            );
        }
        assert_eq!(Priority::from_wire("urgent"), None);
        assert_eq!(Category::from_wire("unknown"), None);
    }

    #[test]
    fn default_priorities_follow_the_product_rules() {
        use Category as C;
        let expect = [
            (C::FileActivity, Priority::Low),
            (C::ToolActivity, Priority::Low),
            (C::AgentStarted, Priority::Normal),
            (C::ToolCompleted, Priority::Normal),
            (C::TaskCompleted, Priority::High),
            (C::TestsFailed, Priority::High),
            (C::BuildFailed, Priority::High),
            (C::PermissionRequired, Priority::Critical),
            (C::AgentError, Priority::Critical),
        ];
        for (category, priority) in expect {
            assert_eq!(category.default_priority(), priority, "{category:?}");
        }
    }
}
