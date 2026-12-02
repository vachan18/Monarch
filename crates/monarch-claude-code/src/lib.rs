//! Claude Code connector for Monarch.
//!
//! Claude Code runs [lifecycle hooks](https://code.claude.com/docs/en/hooks) as commands and
//! writes a JSON payload to their stdin. Monarch registers its own desktop executable as an
//! exec-form command hook (`<monarch.exe> --monarch-claude-code-hook --data-dir <dir>`). For
//! each hook invocation the connector:
//!
//! 1. parses the payload, keeping only the fields it maps ([`payload`]); prompts, file contents
//!    and tool output are skipped while parsing and never stored,
//! 2. maps it to a normalized [`monarch_events::AgentEvent`] ([`mapping`]), redacting secrets
//!    from every free-text summary ([`redact`]),
//! 3. posts it to the local event service ([`transport`]), or appends it to a bounded on-disk
//!    buffer when Monarch is not reachable ([`spool`]), and delivers buffered events once the
//!    service answers again.
//!
//! The hook never writes to stdout and always exits 0, and it is registered as an `async` hook,
//! so Claude Code ignores its output: Monarch cannot approve, deny or block anything.
//!
//! [`install`] adds and removes Monarch's hook entries in Claude Code's user `settings.json`
//! without touching anyone else's hooks, and [`status`] reports connector health.

pub mod hook;
pub mod install;
pub mod mapping;
pub mod payload;
pub mod redact;
pub mod spool;
pub mod status;
pub mod transport;

use std::path::{Path, PathBuf};

/// First argument of the hook command. Also identifies Monarch's own entries in
/// `settings.json`, so they can be updated or removed without touching other hooks.
pub const HOOK_ARG: &str = "--monarch-claude-code-hook";
/// Argument that carries the Monarch data directory to the hook process.
pub const DATA_DIR_ARG: &str = "--data-dir";

/// Directory, inside the Monarch data directory, holding the connector's local state
/// (buffered events and the last delivery error).
#[must_use]
pub fn connector_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("connectors").join("claude-code")
}
