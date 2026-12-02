//! Bounded queue of audible announcements (alert sound and/or speech).
//!
//! Audio plays one item at a time, so alerts that arrive while something is playing wait here.
//! The queue never grows without limit: when it is full, a new alert replaces the oldest
//! lower-priority one or is dropped. Identical pending announcements are merged, and items
//! that waited too long are discarded instead of being announced late.

use std::collections::VecDeque;

use crate::model::Priority;
use crate::sound::AlertSound;

pub const DEFAULT_CAPACITY: usize = 6;
/// Announcements older than this when their turn comes are skipped.
pub const DEFAULT_MAX_AGE_MS: i64 = 60_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announcement {
    pub priority: Priority,
    /// Sound to play first, if any.
    pub sound: Option<AlertSound>,
    /// Text to speak, if any.
    pub speech: Option<String>,
    pub enqueued_at_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushOutcome {
    Queued,
    /// An identical announcement is already waiting; it was kept (with the higher priority).
    Merged,
    /// The queue is full of announcements at least as important.
    Dropped,
}

#[derive(Debug)]
pub struct AnnouncementQueue {
    items: VecDeque<Announcement>,
    capacity: usize,
    max_age_ms: i64,
}

impl Default for AnnouncementQueue {
    fn default() -> Self {
        Self::new(DEFAULT_CAPACITY, DEFAULT_MAX_AGE_MS)
    }
}

impl AnnouncementQueue {
    #[must_use]
    pub fn new(capacity: usize, max_age_ms: i64) -> Self {
        let capacity = capacity.max(1);
        Self {
            items: VecDeque::with_capacity(capacity),
            capacity,
            max_age_ms,
        }
    }

    pub fn push(&mut self, announcement: Announcement) -> PushOutcome {
        if let Some(existing) = self
            .items
            .iter_mut()
            .find(|a| a.speech == announcement.speech && a.sound == announcement.sound)
        {
            existing.priority = existing.priority.max(announcement.priority);
            return PushOutcome::Merged;
        }
        if self.items.len() >= self.capacity {
            // Evict the oldest item with the lowest priority, if it is less important.
            let victim = self
                .items
                .iter()
                .enumerate()
                .min_by_key(|(index, a)| (a.priority, *index))
                .filter(|(_, a)| a.priority < announcement.priority)
                .map(|(index, _)| index);
            match victim {
                Some(index) => {
                    self.items.remove(index);
                }
                None => return PushOutcome::Dropped,
            }
        }
        self.items.push_back(announcement);
        PushOutcome::Queued
    }

    /// The next announcement to play: highest priority first, oldest first within a priority.
    /// Expired items are discarded.
    pub fn pop(&mut self, now_ms: i64) -> Option<Announcement> {
        let max_age = self.max_age_ms;
        self.items
            .retain(|a| now_ms.saturating_sub(a.enqueued_at_ms) <= max_age);
        let index = self
            .items
            .iter()
            .enumerate()
            .max_by_key(|(index, a)| (a.priority, std::cmp::Reverse(*index)))
            .map(|(index, _)| index)?;
        self.items.remove(index)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(priority: Priority, speech: &str, at: i64) -> Announcement {
        Announcement {
            priority,
            sound: Some(AlertSound::Important),
            speech: Some(speech.to_owned()),
            enqueued_at_ms: at,
        }
    }

    #[test]
    fn plays_by_priority_then_age() {
        let mut queue = AnnouncementQueue::new(10, 1_000);
        queue.push(item(Priority::High, "a", 0));
        queue.push(item(Priority::Critical, "b", 1));
        queue.push(item(Priority::High, "c", 2));
        let order: Vec<_> = std::iter::from_fn(|| queue.pop(10))
            .map(|a| a.speech.expect("speech"))
            .collect();
        assert_eq!(order, ["b", "a", "c"]);
    }

    #[test]
    fn identical_announcements_are_merged() {
        let mut queue = AnnouncementQueue::new(10, 1_000);
        assert_eq!(
            queue.push(item(Priority::High, "x", 0)),
            PushOutcome::Queued
        );
        assert_eq!(
            queue.push(item(Priority::Critical, "x", 1)),
            PushOutcome::Merged
        );
        assert_eq!(queue.len(), 1);
        assert_eq!(queue.pop(2).expect("item").priority, Priority::Critical);
    }

    #[test]
    fn full_queue_evicts_less_important_items_only() {
        let mut queue = AnnouncementQueue::new(2, 1_000);
        queue.push(item(Priority::High, "a", 0));
        queue.push(item(Priority::Normal, "b", 1));
        assert_eq!(
            queue.push(item(Priority::Normal, "c", 2)),
            PushOutcome::Dropped
        );
        assert_eq!(
            queue.push(item(Priority::Critical, "d", 3)),
            PushOutcome::Queued
        );
        let order: Vec<_> = std::iter::from_fn(|| queue.pop(10))
            .map(|a| a.speech.expect("speech"))
            .collect();
        assert_eq!(order, ["d", "a"]);
    }

    #[test]
    fn expired_items_are_skipped() {
        let mut queue = AnnouncementQueue::new(5, 100);
        queue.push(item(Priority::Critical, "old", 0));
        queue.push(item(Priority::High, "new", 150));
        assert_eq!(
            queue.pop(200).and_then(|a| a.speech).as_deref(),
            Some("new")
        );
        assert!(queue.is_empty());
    }
}
