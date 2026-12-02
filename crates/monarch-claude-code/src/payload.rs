//! The subset of the Claude Code hook input that Monarch maps.
//!
//! Only metadata fields are declared. Everything else in the payload — `prompt`,
//! `tool_response`, `last_assistant_message`, file contents inside `tool_input`, the transcript
//! path — is skipped by the parser and never held in a Monarch data structure.
//!
//! Parsing is lenient: a missing field, or a field whose type differs from what the
//! documentation describes, becomes `None` instead of rejecting the whole payload, so a future
//! Claude Code version that changes one field does not stop all events.

use std::io::Read;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};

/// Hook input fields used by [`crate::mapping`]. Field names follow the hooks reference.
#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct HookInput {
    #[serde(deserialize_with = "lenient")]
    pub hook_event_name: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub session_id: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub cwd: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub tool_name: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub tool_use_id: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub tool_input: Option<ToolInput>,
    /// `SessionStart`: `startup`, `resume`, `clear`, `compact`, `fork`.
    #[serde(deserialize_with = "lenient")]
    pub source: Option<String>,
    /// `SessionEnd`: `clear`, `resume`, `logout`, `prompt_input_exit`, `other`.
    #[serde(deserialize_with = "lenient")]
    pub reason: Option<String>,
    /// `Notification`: `permission_prompt`, `idle_prompt`, `elicitation_dialog`, …
    #[serde(deserialize_with = "lenient")]
    pub notification_type: Option<String>,
    /// `StopFailure`: error type such as `rate_limit`. (`PostToolUseFailure` also has an
    /// `error` string holding tool output; the mapping never uses it for that event.)
    #[serde(deserialize_with = "lenient")]
    pub error: Option<String>,
    /// `PostToolUseFailure`: the user interrupted the tool.
    #[serde(deserialize_with = "lenient")]
    pub is_interrupt: Option<bool>,
    /// `TaskCompleted`: the task's title.
    #[serde(deserialize_with = "lenient")]
    pub task_subject: Option<String>,
}

/// Tool arguments used to describe a tool call. Contents (`content`, `old_string`,
/// `new_string`, `command`, `prompt`, …) are deliberately not declared.
#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ToolInput {
    /// Short description Claude writes for `Bash`, `PowerShell` and `Agent` calls.
    #[serde(deserialize_with = "lenient")]
    pub description: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub file_path: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub notebook_path: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub url: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub subagent_type: Option<String>,
}

/// Deserializes `T`, or `None` if the value has a different shape.
fn lenient<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
}

/// Largest payload read from stdin. Tool output can be large; unknown fields are skipped while
/// streaming, so this bounds the work done, not memory held.
pub const MAX_INPUT_BYTES: u64 = 64 * 1024 * 1024;

/// Why a payload could not be read.
#[derive(Debug, thiserror::Error)]
#[error("invalid hook payload: {0}")]
pub struct PayloadError(#[from] serde_json::Error);

/// Parses one hook payload from `reader`, reading at most [`MAX_INPUT_BYTES`].
///
/// # Errors
///
/// Returns [`PayloadError`] if the input is not a JSON object or is truncated by the limit.
pub fn parse(reader: impl Read) -> Result<HookInput, PayloadError> {
    let reader = std::io::BufReader::new(reader.take(MAX_INPUT_BYTES));
    Ok(serde_json::from_reader(reader)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_metadata_and_skips_content() {
        let input = parse(
            br#"{
                "session_id": "abc123",
                "hook_event_name": "PreToolUse",
                "cwd": "C:\\work\\demo",
                "tool_name": "Write",
                "tool_input": { "file_path": "C:\\work\\demo\\a.txt", "content": "secret body" },
                "tool_use_id": "toolu_01",
                "prompt": "do something private"
            }"# as &[u8],
        )
        .expect("parse");
        assert_eq!(input.session_id.as_deref(), Some("abc123"));
        assert_eq!(input.tool_name.as_deref(), Some("Write"));
        let tool_input = input.tool_input.expect("tool input");
        assert_eq!(
            tool_input.file_path.as_deref(),
            Some("C:\\work\\demo\\a.txt")
        );
        assert!(!format!("{tool_input:?}").contains("secret body"));
    }

    #[test]
    fn unexpected_types_become_none() {
        let input = parse(
            br#"{"hook_event_name":"Stop","session_id":42,"tool_input":"text","is_interrupt":"yes"}"#
                as &[u8],
        )
        .expect("parse");
        assert_eq!(input.hook_event_name.as_deref(), Some("Stop"));
        assert_eq!(input.session_id, None);
        assert_eq!(input.tool_input, None);
        assert_eq!(input.is_interrupt, None);
    }

    #[test]
    fn rejects_garbage() {
        // serde accepts a sequence for a struct; an empty one carries nothing to map.
        assert_eq!(parse(b"[]" as &[u8]).ok(), Some(HookInput::default()));
        assert!(parse(b"\"text\"" as &[u8]).is_err());
        assert!(parse(b"not json" as &[u8]).is_err());
        assert!(parse(b"" as &[u8]).is_err());
    }
}
