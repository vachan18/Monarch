//! One hook invocation: payload in, event delivered or buffered, nothing out.
//!
//! The process must never disturb Claude Code: it writes nothing to stdout or stderr, always
//! exits with status 0, and reads all of stdin so Claude Code never sees a broken pipe.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use monarch_events::AgentEvent;

use crate::mapping::{MappingContext, map_hook};
use crate::payload::{self, HookInput};
use crate::redact::Redactor;
use crate::spool::{DrainStep, Spool};
use crate::status::{clear_error, record_error};
use crate::transport::{Delivery, ServiceInfo, Timeouts, post_event, read_service_file};
use crate::{DATA_DIR_ARG, connector_dir};

/// Most buffered events a single hook invocation re-sends, so one hook never runs long.
pub const DRAIN_LIMIT_PER_HOOK: usize = 100;

/// Where and how to deliver.
#[derive(Debug, Clone)]
pub struct HookConfig {
    /// The Monarch data directory (holds `event-service.json` and the connector directory).
    pub data_dir: PathBuf,
    pub timeouts: Timeouts,
    pub drain_limit: usize,
}

impl HookConfig {
    #[must_use]
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            timeouts: Timeouts::default(),
            drain_limit: DRAIN_LIMIT_PER_HOOK,
        }
    }
}

/// What a hook invocation did (for tests and diagnostics).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookOutcome {
    /// The hook or notification type is not reported, or the payload had no session id.
    Ignored,
    /// The event was stored; `drained` buffered events were delivered after it.
    Delivered { drained: usize },
    /// Monarch was unreachable; the event was buffered.
    Buffered,
    /// Monarch refused the event for good; it was dropped.
    Rejected,
}

/// Runs the hook for this process. `args` are the arguments after [`crate::HOOK_ARG`].
///
/// Reads the payload from stdin and returns once the event is delivered or buffered. Errors
/// are recorded in the connector directory, never reported to Claude Code.
pub fn run(args: impl IntoIterator<Item = OsString>) {
    let now_ms = now_ms();
    let data_dir = data_dir_arg(args);
    let mut stdin = io::stdin().lock();
    let input = payload::parse(&mut stdin);
    // Consume anything left (oversized payloads) so the writer never gets a broken pipe.
    let _ = io::copy(&mut stdin, &mut io::sink());

    let (Some(data_dir), Ok(input)) = (data_dir, input) else {
        return;
    };
    let ctx = MappingContext {
        now_ms,
        project_dir: std::env::var("CLAUDE_PROJECT_DIR").ok(),
        random_id: random_id(),
        redactor: Redactor::from_env(),
    };
    let _ = handle(&input, &ctx, &HookConfig::new(data_dir));
}

/// Maps and delivers one payload.
pub fn handle(input: &HookInput, ctx: &MappingContext, config: &HookConfig) -> HookOutcome {
    match map_hook(input, ctx) {
        Some(event) if event.validate().is_ok() => deliver(&event, config, ctx.now_ms),
        _ => HookOutcome::Ignored,
    }
}

fn deliver(event: &AgentEvent, config: &HookConfig, now_ms: i64) -> HookOutcome {
    let dir = connector_dir(&config.data_dir);
    let spool = Spool::new(&dir);
    let service = match read_service_file(&config.data_dir) {
        Ok(service) => service,
        Err(error) => {
            buffer(&spool, event, &dir, now_ms, &error.to_string());
            return HookOutcome::Buffered;
        }
    };
    let Ok(body) = serde_json::to_vec(event) else {
        return HookOutcome::Rejected;
    };
    match post_event(&service, &body, config.timeouts) {
        Delivery::Delivered => {
            clear_error(&dir);
            let drained = drain(&spool, &service, config);
            HookOutcome::Delivered { drained }
        }
        Delivery::Rejected { status } => {
            record_error(
                &dir,
                now_ms,
                &format!("Monarch rejected an event (HTTP {status})"),
            );
            HookOutcome::Rejected
        }
        Delivery::Retry { reason } => {
            buffer(&spool, event, &dir, now_ms, &reason);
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

/// The value following `--data-dir`, if present and absolute.
fn data_dir_arg(args: impl IntoIterator<Item = OsString>) -> Option<PathBuf> {
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == DATA_DIR_ARG {
            let dir = PathBuf::from(args.next()?);
            return dir.is_absolute().then_some(dir);
        }
    }
    None
}

fn now_ms() -> i64 {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
}

/// 128 random bits as hex. Falls back to time and process id if the OS RNG fails, which only
/// risks a duplicate id, never a crash.
fn random_id() -> String {
    let mut bytes = [0_u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        bytes = (nanos ^ (u128::from(std::process::id()) << 96)).to_le_bytes();
    }
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_data_dir_argument() {
        let absolute = std::env::temp_dir();
        let args = |values: &[&std::ffi::OsStr]| {
            values.iter().map(|v| v.to_os_string()).collect::<Vec<_>>()
        };
        assert_eq!(
            data_dir_arg(args(&["--data-dir".as_ref(), absolute.as_os_str()])),
            Some(absolute.clone())
        );
        assert_eq!(
            data_dir_arg(args(&["--data-dir".as_ref(), "relative".as_ref()])),
            None
        );
        assert_eq!(data_dir_arg(args(&["--data-dir".as_ref()])), None);
        assert_eq!(data_dir_arg(args(&[])), None);
    }

    #[test]
    fn random_ids_are_unique_hex() {
        let a = random_id();
        assert_eq!(a.len(), 32);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, random_id());
    }
}
