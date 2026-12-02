//! One hook invocation: payload in, event delivered or buffered, nothing out.
//!
//! The process must never disturb Claude Code: it writes nothing to stdout or stderr, always
//! exits with status 0, and reads all of stdin so Claude Code never sees a broken pipe.

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;

use monarch_hook_runtime::delivery::deliver;
pub use monarch_hook_runtime::delivery::{DRAIN_LIMIT_PER_HOOK, HookConfig, HookOutcome};
use monarch_hook_runtime::process::{data_dir_arg, now_ms, random_id};

use crate::CONNECTOR_NAME;
use crate::mapping::{MappingContext, map_hook};
use crate::payload::{self, HookInput};
use crate::redact::Redactor;

/// Delivery settings for the Claude Code connector in `data_dir`.
#[must_use]
pub fn config(data_dir: PathBuf) -> HookConfig {
    HookConfig::new(data_dir, CONNECTOR_NAME)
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
    let _ = handle(&input, &ctx, &config(data_dir));
}

/// Maps and delivers one payload.
pub fn handle(input: &HookInput, ctx: &MappingContext, config: &HookConfig) -> HookOutcome {
    match map_hook(input, ctx) {
        Some(event) if event.validate().is_ok() => deliver(&event, config, ctx.now_ms),
        _ => HookOutcome::Ignored,
    }
}
