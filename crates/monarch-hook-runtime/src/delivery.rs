//! Delivers one event from a hook process: post it, or buffer it when Monarch is unreachable,
//! then re-send buffered events once the service answers again.

use std::path::{Path, PathBuf};

use monarch_events::AgentEvent;

use crate::local_state::{clear_error, record_error};
use crate::spool::{DrainStep, Spool};
use crate::transport::{Delivery, ServiceInfo, Timeouts, post_event, read_service_file};

/// Most buffered events a single hook invocation re-sends by default, so one hook never runs
/// long.
pub const DRAIN_LIMIT_PER_HOOK: usize = 100;

/// Where and how to deliver.
#[derive(Debug, Clone)]
pub struct HookConfig {
    /// The Monarch data directory (holds `event-service.json`).
    pub data_dir: PathBuf,
    /// The connector's own directory (buffer and last error); see [`crate::connector_dir`].
    pub connector_dir: PathBuf,
    pub timeouts: Timeouts,
    pub drain_limit: usize,
}

impl HookConfig {
    /// Default timeouts and drain limit for the connector named `connector`.
    #[must_use]
    pub fn new(data_dir: PathBuf, connector: &str) -> Self {
        Self {
            connector_dir: crate::connector_dir(&data_dir, connector),
            data_dir,
            timeouts: Timeouts::default(),
            drain_limit: DRAIN_LIMIT_PER_HOOK,
        }
    }
}

/// What a hook invocation did (for tests and diagnostics).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookOutcome {
    /// The payload is not reported (unknown event, missing session id, …).
    Ignored,
    /// The event was stored; `drained` buffered events were delivered after it.
    Delivered { drained: usize },
    /// Monarch was unreachable; the event was buffered.
    Buffered,
    /// Monarch refused the event for good; it was dropped.
    Rejected,
}

/// Delivers `event` (which the caller has validated), buffering it if Monarch is unreachable.
#[must_use]
pub fn deliver(event: &AgentEvent, config: &HookConfig, now_ms: i64) -> HookOutcome {
    let dir = &config.connector_dir;
    let spool = Spool::new(dir);
    let service = match read_service_file(&config.data_dir) {
        Ok(service) => service,
        Err(error) => {
            buffer(&spool, event, dir, now_ms, &error.to_string());
            return HookOutcome::Buffered;
        }
    };
    let Ok(body) = serde_json::to_vec(event) else {
        return HookOutcome::Rejected;
    };
    match post_event(&service, &body, config.timeouts) {
        Delivery::Delivered => {
            clear_error(dir);
            let drained = drain(&spool, &service, config);
            HookOutcome::Delivered { drained }
        }
        Delivery::Rejected { status } => {
            record_error(
                dir,
                now_ms,
                &format!("Monarch rejected an event (HTTP {status})"),
            );
            HookOutcome::Rejected
        }
        Delivery::Retry { reason } => {
            buffer(&spool, event, dir, now_ms, &reason);
            HookOutcome::Buffered
        }
    }
}

fn buffer(spool: &Spool, event: &AgentEvent, dir: &Path, now_ms: i64, reason: &str) {
    match spool.push(event) {
        Ok(()) => record_error(dir, now_ms, reason),
        Err(error) => record_error(
            dir,
            now_ms,
            &format!(
                "{reason}; the event could not be buffered ({})",
                error.kind()
            ),
        ),
    }
}

/// Re-sends buffered events, unless another hook is already doing so. Returns how many were
/// removed from the buffer.
fn drain(spool: &Spool, service: &ServiceInfo, config: &HookConfig) -> usize {
    if spool.is_empty() {
        return 0;
    }
    let result = spool.drain(config.drain_limit, false, |event| {
        let Ok(body) = serde_json::to_vec(event) else {
            return DrainStep::Remove;
        };
        match post_event(service, &body, config.timeouts) {
            Delivery::Delivered | Delivery::Rejected { .. } => DrainStep::Remove,
            Delivery::Retry { .. } => DrainStep::Stop,
        }
    });
    result.ok().flatten().map_or(0, |summary| summary.removed)
}

#[cfg(test)]
mod tests {
    use monarch_events::{AgentKind, EventKind, SCHEMA_VERSION};

    use super::*;
    use crate::local_state::read_error;

    #[test]
    fn buffers_when_monarch_has_not_started() {
        let dir = tempfile::tempdir().expect("tempdir");
        let config = HookConfig::new(dir.path().to_path_buf(), "test-agent");
        assert_eq!(
            config.connector_dir,
            dir.path().join("connectors").join("test-agent")
        );
        let event = AgentEvent {
            schema_version: SCHEMA_VERSION,
            event_id: "e1".to_owned(),
            agent: AgentKind::Antigravity,
            session_id: "s1".to_owned(),
            kind: EventKind::SessionStarted,
            occurred_at_ms: 1,
            workspace: None,
            tool_name: None,
            summary: None,
            outcome: None,
        };
        assert_eq!(deliver(&event, &config, 7), HookOutcome::Buffered);
        assert_eq!(Spool::new(&config.connector_dir).len().expect("len"), 1);
        let error = read_error(&config.connector_dir).expect("error");
        assert_eq!(error.at_ms, 7);
        assert!(error.message.contains("not been started"));
    }
}
