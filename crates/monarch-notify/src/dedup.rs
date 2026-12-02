//! Suppresses repeated alerts for the same thing.
//!
//! Agents can report one situation more than once: Claude Code, for example, sends both a
//! `PermissionRequest` and a `permission_prompt` notification for the same prompt, and a busy
//! session finishes many tools in a row. Within [`Deduplicator::window_ms`] only the first
//! alert per `(agent, session, category)` is delivered.

use std::collections::HashMap;

use monarch_events::AgentKind;

use crate::model::Category;

/// Default time during which a repeat of the same alert is suppressed.
pub const DEFAULT_WINDOW_MS: i64 = 30_000;
/// Upper bound on remembered keys, so memory stays bounded with many sessions.
const MAX_KEYS: usize = 1024;

type Key = (AgentKind, String, Category);

#[derive(Debug)]
pub struct Deduplicator {
    window_ms: i64,
    last_seen: HashMap<Key, i64>,
}

impl Default for Deduplicator {
    fn default() -> Self {
        Self::new(DEFAULT_WINDOW_MS)
    }
}

impl Deduplicator {
    #[must_use]
    pub fn new(window_ms: i64) -> Self {
        Self {
            window_ms: window_ms.max(0),
            last_seen: HashMap::new(),
        }
    }

    #[must_use]
    pub const fn window_ms(&self) -> i64 {
        self.window_ms
    }

    /// Returns `true` (and remembers the alert) if no identical alert was delivered within
    /// the window; `false` for a duplicate.
    pub fn admit(
        &mut self,
        agent: AgentKind,
        session_id: &str,
        category: Category,
        now_ms: i64,
    ) -> bool {
        let key = (agent, session_id.to_owned(), category);
        if let Some(&at) = self.last_seen.get(&key)
            && now_ms.saturating_sub(at) < self.window_ms
        {
            return false;
        }
        if self.last_seen.len() >= MAX_KEYS {
            let window = self.window_ms;
            self.last_seen
                .retain(|_, at| now_ms.saturating_sub(*at) < window);
            if self.last_seen.len() >= MAX_KEYS {
                // Every entry is recent: drop the oldest to stay bounded.
                if let Some(oldest) = self
                    .last_seen
                    .iter()
                    .min_by_key(|(_, at)| **at)
                    .map(|(k, _)| k.clone())
                {
                    self.last_seen.remove(&oldest);
                }
            }
        }
        self.last_seen.insert(key, now_ms);
        true
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.last_seen.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLAUDE: AgentKind = AgentKind::ClaudeCode;

    #[test]
    fn repeats_within_the_window_are_suppressed() {
        let mut dedup = Deduplicator::new(1_000);
        assert!(dedup.admit(CLAUDE, "s1", Category::PermissionRequired, 0));
        assert!(!dedup.admit(CLAUDE, "s1", Category::PermissionRequired, 999));
        assert!(dedup.admit(CLAUDE, "s1", Category::PermissionRequired, 1_000));
    }

    #[test]
    fn different_sessions_agents_and_categories_are_independent() {
        let mut dedup = Deduplicator::new(1_000);
        assert!(dedup.admit(CLAUDE, "s1", Category::TaskCompleted, 0));
        assert!(dedup.admit(CLAUDE, "s2", Category::TaskCompleted, 0));
        assert!(dedup.admit(AgentKind::Antigravity, "s1", Category::TaskCompleted, 0));
        assert!(dedup.admit(CLAUDE, "s1", Category::TestsFailed, 0));
    }

    #[test]
    fn memory_stays_bounded() {
        let mut dedup = Deduplicator::new(i64::MAX);
        for n in 0..(MAX_KEYS + 50) {
            let at = i64::try_from(n).expect("small");
            assert!(dedup.admit(CLAUDE, &format!("s{n}"), Category::TaskCompleted, at));
        }
        assert!(dedup.len() <= MAX_KEYS);
        // The newest key is still remembered.
        assert!(!dedup.admit(
            CLAUDE,
            &format!("s{}", MAX_KEYS + 49),
            Category::TaskCompleted,
            0
        ));
    }
}
