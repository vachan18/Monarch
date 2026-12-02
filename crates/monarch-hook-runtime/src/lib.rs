//! Shared runtime for Monarch's hook-based agent connectors.
//!
//! Coding agents such as Claude Code and Google Antigravity run hook commands and pass a JSON
//! payload on stdin. Each connector crate (`monarch-claude-code`, `monarch-antigravity`) owns
//! everything provider-specific — the payload schema, the mapping to normalized events, and the
//! hook configuration format. This crate holds the parts that are the same for every provider:
//!
//! - [`delivery`]: post an event to the local event service, or buffer it when Monarch is not
//!   reachable, and deliver buffered events once it answers again,
//! - [`transport`]: the minimal loopback HTTP client used by the short-lived hook process,
//! - [`spool`]: the bounded on-disk buffer,
//! - [`local_state`]: the last delivery error, read by connector diagnostics,
//! - [`redact`]: secret removal for every free-text summary,
//! - [`text`]: bounded single-line text helpers used by the mappings,
//! - [`config_file`]: safe read / backup / atomic write of an agent's JSON config file,
//! - [`process`]: hook-process helpers (arguments, clock, random ids).

pub mod config_file;
pub mod delivery;
pub mod local_state;
pub mod process;
pub mod redact;
pub mod spool;
pub mod text;
pub mod transport;

use std::path::{Path, PathBuf};

/// Argument that carries the Monarch data directory to a hook process.
pub const DATA_DIR_ARG: &str = "--data-dir";

/// Directory, inside the Monarch data directory, holding one connector's local state
/// (buffered events and the last delivery error). `name` is a fixed connector name such as
/// `claude-code`.
#[must_use]
pub fn connector_dir(data_dir: &Path, name: &str) -> PathBuf {
    data_dir.join("connectors").join(name)
}
