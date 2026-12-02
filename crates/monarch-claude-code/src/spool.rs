//! Bounded on-disk buffer for events that could not be delivered.
//!
//! When Monarch is not running (or busy), the hook appends the event to `spool.jsonl` in the
//! connector directory instead of losing it. The next hook invocation that delivers an event,
//! and the desktop app on startup, send the buffered events oldest first.
//!
//! - **Bounded:** at most [`MAX_SPOOLED_EVENTS`]; when full, the oldest events are dropped.
//! - **Concurrent:** Claude Code runs hooks in parallel, so every read-modify-write holds an
//!   exclusive OS lock on `spool.lock`. A process that finds the spool being drained skips
//!   draining instead of waiting.
//! - **At-least-once:** an event is removed only after the service acknowledged it (or rejected
//!   it for good). Events carry their original id and timestamp, so a re-send is de-duplicated
//!   by the engine and never moves a session's state backwards.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use monarch_events::AgentEvent;

/// Most events kept while Monarch is unreachable (a few hours of heavy use).
pub const MAX_SPOOLED_EVENTS: usize = 500;
/// Largest spool file read; a valid spool is far smaller (events are at most ~3 KiB).
const MAX_SPOOL_BYTES: u64 = 4 * 1024 * 1024;
const SPOOL_FILE: &str = "spool.jsonl";
const LOCK_FILE: &str = "spool.lock";

/// What to do with a buffered event after a delivery attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrainStep {
    /// Delivered or permanently rejected: remove it and continue.
    Remove,
    /// Not deliverable right now: keep it and everything after it, and stop.
    Stop,
}

/// Result of a drain.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DrainSummary {
    /// Events removed from the buffer.
    pub removed: usize,
    /// Events still buffered.
    pub remaining: usize,
}

/// The buffer in one connector directory.
#[derive(Debug, Clone)]
pub struct Spool {
    dir: PathBuf,
    capacity: usize,
}

impl Spool {
    #[must_use]
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
            capacity: MAX_SPOOLED_EVENTS,
        }
    }

    fn path(&self) -> PathBuf {
        self.dir.join(SPOOL_FILE)
    }

    /// Appends `event`, dropping the oldest events if the buffer is full.
    ///
    /// # Errors
    ///
    /// Returns the I/O error if the directory, lock or file cannot be written.
    pub fn push(&self, event: &AgentEvent) -> io::Result<()> {
        let line = serde_json::to_string(event).map_err(io::Error::other)?;
        let _lock = self.lock(true)?;
        let mut lines = self.read_lines()?;
        if lines.len() < self.capacity {
            let mut file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.path())?;
            return file.write_all(format!("{line}\n").as_bytes());
        }
        let excess = lines.len() + 1 - self.capacity;
        lines.drain(..excess);
        lines.push(line);
        self.rewrite(&lines)
    }

    /// Number of buffered events.
    ///
    /// # Errors
    ///
    /// Returns the I/O error if the lock or file cannot be read.
    pub fn len(&self) -> io::Result<usize> {
        if !self.path().exists() {
            return Ok(0);
        }
        let _lock = self.lock(true)?;
        Ok(self.read_lines()?.len())
    }

    /// Whether nothing is buffered. Cheap: does not take the lock.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        fs::metadata(self.path()).map_or(true, |meta| meta.len() == 0)
    }

    /// Offers up to `limit` buffered events to `deliver`, oldest first, and removes those it
    /// handled. Unparseable lines are dropped.
    ///
    /// With `wait == false`, returns `Ok(None)` without doing anything if another process is
    /// already working on the spool.
    ///
    /// # Errors
    ///
    /// Returns the I/O error if the lock or file cannot be read or rewritten.
    pub fn drain(
        &self,
        limit: usize,
        wait: bool,
        mut deliver: impl FnMut(&AgentEvent) -> DrainStep,
    ) -> io::Result<Option<DrainSummary>> {
        if self.is_empty() {
            return Ok(Some(DrainSummary::default()));
        }
        let Some(_lock) = self.lock_maybe(wait)? else {
            return Ok(None);
        };
        let lines = self.read_lines()?;
        let total = lines.len();
        let mut keep_from = total;
        let mut removed = 0;
        let mut attempted = 0;
        for (index, line) in lines.iter().enumerate() {
            let Ok(event) = serde_json::from_str::<AgentEvent>(line) else {
                removed += 1;
                continue;
            };
            if attempted == limit {
                keep_from = index;
                break;
            }
            attempted += 1;
            match deliver(&event) {
                DrainStep::Remove => removed += 1,
                DrainStep::Stop => {
                    keep_from = index;
                    break;
                }
            }
        }
        // Lines before `keep_from` were removed (delivered, rejected or unparseable).
        let remaining: Vec<String> = lines.into_iter().skip(keep_from).collect();
        if removed > 0 {
            self.rewrite(&remaining)?;
        }
        Ok(Some(DrainSummary {
            removed,
            remaining: remaining.len(),
        }))
    }

    fn lock(&self, wait: bool) -> io::Result<File> {
        self.lock_maybe(wait)?
            .ok_or_else(|| io::Error::new(io::ErrorKind::WouldBlock, "spool is locked"))
    }

    fn lock_maybe(&self, wait: bool) -> io::Result<Option<File>> {
        fs::create_dir_all(&self.dir)?;
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.dir.join(LOCK_FILE))?;
        if wait {
            file.lock()?;
            return Ok(Some(file));
        }
        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(fs::TryLockError::Error(error)) => Err(error),
        }
    }

    /// Non-empty lines of the spool file, oldest first. Must hold the lock.
    fn read_lines(&self) -> io::Result<Vec<String>> {
        let file = match File::open(self.path()) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut contents = String::new();
        file.take(MAX_SPOOL_BYTES).read_to_string(&mut contents)?;
        let mut lines: Vec<String> = contents
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(str::to_owned)
            .collect();
        // A corrupted, oversized file keeps only its newest events.
        if lines.len() > self.capacity {
            lines.drain(..lines.len() - self.capacity);
        }
        Ok(lines)
    }

    /// Atomically replaces the spool with `lines`. Must hold the lock.
    fn rewrite(&self, lines: &[String]) -> io::Result<()> {
        if lines.is_empty() {
            return match fs::remove_file(self.path()) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            };
        }
        let temp = self.dir.join(format!("{SPOOL_FILE}.tmp"));
        let mut contents = lines.join("\n");
        contents.push('\n');
        fs::write(&temp, contents)?;
        fs::rename(&temp, self.path())
    }
}

#[cfg(test)]
mod tests {
    use monarch_events::{AgentKind, EventKind, SCHEMA_VERSION};

    use super::*;

    fn event(id: usize) -> AgentEvent {
        AgentEvent {
            schema_version: SCHEMA_VERSION,
            event_id: format!("e{id}"),
            agent: AgentKind::ClaudeCode,
            session_id: "s1".to_owned(),
            kind: EventKind::ActivityStarted,
            occurred_at_ms: 1_000 + i64::try_from(id).expect("id"),
            workspace: None,
            tool_name: None,
            summary: None,
            outcome: None,
        }
    }

    fn ids(spool: &Spool) -> Vec<String> {
        let mut ids = Vec::new();
        spool
            .drain(usize::MAX, true, |event| {
                ids.push(event.event_id.clone());
                DrainStep::Stop
            })
            .expect("drain");
        ids
    }

    #[test]
    fn delivers_in_order_and_keeps_undelivered_events() {
        let dir = tempfile::tempdir().expect("tempdir");
        let spool = Spool::new(dir.path());
        assert!(spool.is_empty());
        for id in 0..5 {
            spool.push(&event(id)).expect("push");
        }
        assert_eq!(spool.len().expect("len"), 5);

        let mut seen = Vec::new();
        let summary = spool
            .drain(usize::MAX, true, |event| {
                seen.push(event.event_id.clone());
                if seen.len() < 3 {
                    DrainStep::Remove
                } else {
                    DrainStep::Stop
                }
            })
            .expect("drain")
            .expect("not locked");
        assert_eq!(seen, ["e0", "e1", "e2"]);
        assert_eq!(
            summary,
            DrainSummary {
                removed: 2,
                remaining: 3
            }
        );
        assert_eq!(ids(&spool), ["e2"]);
        assert_eq!(spool.len().expect("len"), 3);
    }

    #[test]
    fn drain_respects_the_limit_and_removes_the_file_when_done() {
        let dir = tempfile::tempdir().expect("tempdir");
        let spool = Spool::new(dir.path());
        for id in 0..5 {
            spool.push(&event(id)).expect("push");
        }
        let summary = spool
            .drain(2, true, |_| DrainStep::Remove)
            .expect("drain")
            .expect("not locked");
        assert_eq!(
            summary,
            DrainSummary {
                removed: 2,
                remaining: 3
            }
        );
        spool
            .drain(usize::MAX, true, |_| DrainStep::Remove)
            .expect("drain");
        assert!(spool.is_empty());
        assert!(!dir.path().join(SPOOL_FILE).exists());
    }

    #[test]
    fn drops_the_oldest_events_when_full() {
        let dir = tempfile::tempdir().expect("tempdir");
        // Same logic as the production capacity, without 500 file round trips.
        let spool = Spool {
            capacity: 4,
            ..Spool::new(dir.path())
        };
        for id in 0..7 {
            spool.push(&event(id)).expect("push");
        }
        assert_eq!(spool.len().expect("len"), 4);
        assert_eq!(ids(&spool), ["e3"]);
    }

    #[test]
    fn skips_corrupt_lines() {
        let dir = tempfile::tempdir().expect("tempdir");
        let spool = Spool::new(dir.path());
        spool.push(&event(1)).expect("push");
        let mut file = OpenOptions::new()
            .append(true)
            .open(dir.path().join(SPOOL_FILE))
            .expect("open");
        file.write_all(b"{truncated\n").expect("write");
        spool.push(&event(2)).expect("push");

        let mut seen = Vec::new();
        let summary = spool
            .drain(usize::MAX, true, |event| {
                seen.push(event.event_id.clone());
                DrainStep::Remove
            })
            .expect("drain")
            .expect("not locked");
        assert_eq!(seen, ["e1", "e2"]);
        assert_eq!(summary.removed, 3);
    }

    #[test]
    fn concurrent_drain_is_skipped_not_blocked() {
        let dir = tempfile::tempdir().expect("tempdir");
        let spool = Spool::new(dir.path());
        spool.push(&event(1)).expect("push");
        let _held = spool.lock(true).expect("lock");
        let result = spool
            .drain(usize::MAX, false, |_| DrainStep::Remove)
            .expect("drain");
        assert_eq!(result, None);
    }
}
