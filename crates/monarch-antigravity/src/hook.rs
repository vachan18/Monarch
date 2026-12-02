//! One hook invocation: payload in, neutral response out, event delivered or buffered.
//!
//! Antigravity reads a JSON response from a hook's stdout and, as far as its documentation
//! and release notes show, waits for the hook before continuing. So the process:
//!
//! - always writes a neutral response ([`response`]) and exits with status 0, even when the
//!   payload is invalid or Monarch is not running,
//! - writes the response before delivering, so a slow delivery can never change what
//!   Antigravity sees,
//! - reads all of stdin, so Antigravity never sees a broken pipe,
//! - delivers with short timeouts ([`timeouts`]) and re-sends at most
//!   [`DRAIN_LIMIT_PER_HOOK`] buffered events, so it adds little latency to the agent.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Duration;

use monarch_hook_runtime::delivery::deliver;
pub use monarch_hook_runtime::delivery::{HookConfig, HookOutcome};
use monarch_hook_runtime::process::{data_dir_arg, now_ms, random_id};
use monarch_hook_runtime::redact::Redactor;
use monarch_hook_runtime::transport::Timeouts;

use crate::CONNECTOR_NAME;
use crate::mapping::{MappingContext, map_hook};
use crate::payload::{self, HookInput};

/// Buffered events one hook invocation re-sends at most. Lower than for Claude Code, whose
/// hooks run in the background, because an Antigravity hook delays the agent.
pub const DRAIN_LIMIT_PER_HOOK: usize = 25;

/// Short timeouts: a loopback request to a running Monarch takes milliseconds. The connect
/// timeout bounds the wait when a stale service file points at a closed port.
#[must_use]
pub const fn timeouts() -> Timeouts {
    Timeouts {
        connect: Duration::from_millis(300),
        io: Duration::from_secs(4),
    }
}

/// Delivery settings for the Antigravity connector in `data_dir`.
#[must_use]
pub fn config(data_dir: PathBuf) -> HookConfig {
    HookConfig {
        timeouts: timeouts(),
        drain_limit: DRAIN_LIMIT_PER_HOOK,
        ..HookConfig::new(data_dir, CONNECTOR_NAME)
    }
}

/// The response Monarch writes for `hook_event_name`. It never influences the agent:
///
/// - `PreToolUse`: `decision` is required; `allow` hands the call to the next hook or
///   Antigravity's default permission policy. It is not `auto_approve`, so anything that would
///   prompt still prompts.
/// - every other event: `{}`. All response fields are optional for `SessionStart`,
///   `PreInvocation`, `PostInvocation` and `PostToolUse`; for `Stop`, a missing decision is
///   not `continue`, so the agent stops as it would without the hook.
#[must_use]
pub fn response(hook_event_name: Option<&str>) -> &'static str {
    match hook_event_name {
        Some("PreToolUse") => r#"{"decision":"allow"}"#,
        _ => "{}",
    }
}

/// Runs the hook for this process. `args` are the arguments after [`crate::HOOK_ARG`].
pub fn run(args: impl IntoIterator<Item = OsString>) {
    let now_ms = now_ms();
    let data_dir = data_dir_arg(args);
    let mut stdin = io::stdin().lock();
    let input = payload::parse(&mut stdin);
    // Consume anything left (oversized payloads) so the writer never gets a broken pipe.
    let _ = io::copy(&mut stdin, &mut io::sink());

    let hook_event_name = input
        .as_ref()
        .ok()
        .and_then(|input| input.hook_event_name.as_deref());
    let mut stdout = io::stdout().lock();
    let _ = stdout.write_all(response(hook_event_name).as_bytes());
    let _ = stdout.flush();
    drop(stdout);

    let (Some(data_dir), Ok(input)) = (data_dir, input) else {
        return;
    };
    let ctx = MappingContext {
        now_ms,
        random_id: random_id(),
        redactor: Redactor::from_env(),
    };
    let _ = handle(&input, &ctx, &config(data_dir));
}

/// Maps and delivers one payload.
pub fn handle(input: &HookInput, ctx: &MappingContext, config: &HookConfig) -> HookOutcome {
    match map_hook(input, ctx) {
        Some(event) if event.validate().is_ok() => deliver(&event, config, ctx.now_ms),
        _ => HookOutcome::Ignored,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn responses_are_neutral_json() {
        for hook in [
            None,
            Some("SessionStart"),
            Some("PreInvocation"),
            Some("PreToolUse"),
            Some("PostToolUse"),
            Some("PostInvocation"),
            Some("Stop"),
            Some("Unknown"),
        ] {
            let value: serde_json::Value =
                serde_json::from_str(response(hook)).expect("valid JSON");
            let object = value.as_object().expect("object");
            if hook == Some("PreToolUse") {
                assert_eq!(object.len(), 1);
                assert_eq!(object["decision"], "allow");
            } else {
                assert!(object.is_empty(), "{hook:?}");
            }
        }
    }

    #[test]
    fn uses_its_own_connector_directory_and_short_timeouts() {
        let data_dir = std::env::temp_dir();
        let config = config(data_dir.clone());
        assert_eq!(config.connector_dir, crate::connector_dir(&data_dir));
        assert!(config.timeouts.connect <= Duration::from_millis(500));
        assert_eq!(config.drain_limit, DRAIN_LIMIT_PER_HOOK);
    }
}
