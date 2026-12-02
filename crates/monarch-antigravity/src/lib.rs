//! Google Antigravity connector for Monarch.
//!
//! Antigravity runs [hooks](https://antigravity.google/docs/hooks) declared in `hooks.json` as
//! shell commands and writes a JSON payload to their stdin. Monarch registers its own desktop
//! executable as a command hook (`<monarch.exe> --monarch-antigravity-hook --data-dir <dir>`)
//! for the six documented events: `SessionStart`, `PreInvocation`, `PreToolUse`,
//! `PostToolUse`, `PostInvocation` and `Stop`. For each hook invocation the connector:
//!
//! 1. parses the payload, keeping only the fields it maps ([`payload`]); `lastUserInput`, tool
//!    arguments other than a file path or summary, error text and transcript paths are skipped
//!    while parsing and never stored,
//! 2. maps it to a normalized [`monarch_events::AgentEvent`] keyed by the `conversationId`
//!    ([`mapping`]), redacting secrets from every free-text summary,
//! 3. answers Antigravity with a neutral response ([`hook::response`]): `PreToolUse` gets
//!    `{"decision":"allow"}`, which defers to Antigravity's own permission policy (it never
//!    approves anything), every other event gets `{}`,
//! 4. posts the event to the local event service, or buffers it when Monarch is not reachable
//!    (`monarch-hook-runtime`), and delivers buffered events once the service answers again.
//!
//! The hook always exits 0. Antigravity has no hook for permission prompts and no session-end
//! hook, so Monarch reports neither: `Stop` marks the end of one agent turn, not of the
//! conversation.
//!
//! [`install`] adds and removes Monarch's named entry in the global `hooks.json` and in
//! workspace `.agents/hooks.json` files without touching other entries, [`workspaces`] remembers
//! which workspaces Monarch configured, and [`status`] reports connector health.

pub mod hook;
pub mod install;
pub mod mapping;
pub mod payload;
pub mod status;
pub mod workspaces;

pub use monarch_hook_runtime::DATA_DIR_ARG;

use std::path::{Path, PathBuf};

/// First argument of the hook command. Also identifies Monarch's own entries in `hooks.json`,
/// so they can be updated or removed without touching other hooks.
pub const HOOK_ARG: &str = "--monarch-antigravity-hook";
/// Name of the connector directory.
pub const CONNECTOR_NAME: &str = "antigravity";

/// Directory, inside the Monarch data directory, holding the connector's local state
/// (buffered events, the last delivery error and the configured workspaces).
#[must_use]
pub fn connector_dir(data_dir: &Path) -> PathBuf {
    monarch_hook_runtime::connector_dir(data_dir, CONNECTOR_NAME)
}
