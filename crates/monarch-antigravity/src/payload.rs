//! The subset of the Antigravity hook input that Monarch maps.
//!
//! Field names follow the [hooks documentation](https://antigravity.google/docs/hooks)
//! (camelCase). Only metadata is declared. `lastUserInput`, `transcriptPath`,
//! `artifactDirectoryPath`, tool arguments other than a file path, a summary or an MCP server
//! and tool name, and the text of `error` are skipped by the parser and never held in a Monarch
//! data structure (for `error`, only whether it is non-empty is kept).
//!
//! Parsing is lenient, because the payload is produced from protocol buffers:
//!
//! - zero values may be omitted (`invocationNum: 0`, an empty `error`, `fullyIdle: false`),
//! - 64-bit integers may arrive as JSON strings (`"stepIdx": "3"`),
//! - `toolCall.args` may be an object or a JSON-encoded string,
//! - a field whose type differs from the documentation becomes `None` instead of rejecting the
//!   whole payload, so a future Antigravity version that changes one field does not stop all
//!   events.

use std::io::Read;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// Hook input fields used by [`crate::mapping`].
#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HookInput {
    #[serde(deserialize_with = "lenient")]
    pub hook_event_name: Option<String>,
    /// The conversation (Monarch session) identifier. Antigravity has no separate session id.
    #[serde(deserialize_with = "lenient")]
    pub conversation_id: Option<String>,
    /// Absolute paths of the workspace folders; non-string entries are dropped.
    #[serde(deserialize_with = "strings")]
    pub workspace_paths: Vec<String>,
    /// The agent's default command directory; empty when there is no workspace.
    #[serde(deserialize_with = "lenient")]
    pub cwd: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub model_name: Option<String>,
    /// `PreToolUse` / `PostToolUse`.
    #[serde(deserialize_with = "lenient")]
    pub tool_call: Option<ToolCall>,
    #[serde(deserialize_with = "integer")]
    pub step_idx: Option<u64>,
    /// `PostToolUse` and `Stop`: whether `error` held a non-empty message. The text itself can
    /// contain tool output and is never kept.
    #[serde(rename = "error", deserialize_with = "non_empty_text")]
    pub has_error: bool,
    /// `PreInvocation` / `PostInvocation`: 0-based model call index within the turn.
    #[serde(deserialize_with = "integer")]
    pub invocation_num: Option<u64>,
    /// `Stop`: why the agent stopped (`NO_TOOL_CALL`, `ERROR`, `USER_CANCELED`, …).
    #[serde(deserialize_with = "lenient")]
    pub termination_reason: Option<String>,
}

/// A tool call (`toolCall`).
#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ToolCall {
    /// Matches between `PreToolUse` and `PostToolUse` of the same call.
    #[serde(deserialize_with = "identifier")]
    pub id: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub name: Option<String>,
    #[serde(deserialize_with = "tool_args")]
    pub args: Option<ToolArgs>,
}

/// Tool arguments used to describe a call. Contents (`Content`, `Replacement`, `CommandLine`,
/// `query`, …) are deliberately not declared.
#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ToolArgs {
    /// `read_file`, `write_file`, `edit_file`.
    #[serde(rename = "Path", alias = "path", deserialize_with = "lenient")]
    pub path: Option<String>,
    /// `run_command`: a short description the agent writes for the command.
    #[serde(
        rename = "toolSummary",
        alias = "ToolSummary",
        deserialize_with = "lenient"
    )]
    pub tool_summary: Option<String>,
    /// `search_web`: the domain the search is restricted to, if any.
    #[serde(alias = "Domain", deserialize_with = "lenient")]
    pub domain: Option<String>,
    /// `call_mcp_tool`.
    #[serde(
        rename = "ServerName",
        alias = "serverName",
        deserialize_with = "lenient"
    )]
    pub server_name: Option<String>,
    /// `call_mcp_tool`.
    #[serde(rename = "ToolName", alias = "toolName", deserialize_with = "lenient")]
    pub tool_name: Option<String>,
}

/// Deserializes `T`, or `None` if the value has a different shape.
fn lenient<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let value = Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
}

/// A non-negative integer given as a JSON number or a decimal string.
fn integer<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u64>, D::Error> {
    Ok(match Value::deserialize(deserializer)? {
        Value::Number(number) => number.as_u64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    })
}

/// A string or integer identifier, as a string.
fn identifier<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    Ok(match Value::deserialize(deserializer)? {
        Value::String(text) => Some(text),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    })
}

/// The string entries of an array.
fn strings<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    Ok(match Value::deserialize(deserializer)? {
        Value::Array(values) => values
            .into_iter()
            .filter_map(|value| match value {
                Value::String(text) => Some(text),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    })
}

/// Whether the value is a string with non-whitespace content. The text is dropped here.
fn non_empty_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(matches!(Value::deserialize(deserializer)?, Value::String(text) if !text.trim().is_empty()))
}

/// Tool arguments as an object, or as a string holding a JSON object.
fn tool_args<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<ToolArgs>, D::Error> {
    let value = match Value::deserialize(deserializer)? {
        Value::String(text) => match serde_json::from_str::<ToolArgs>(&text) {
            Ok(args) => return Ok(Some(args)),
            Err(_) => return Ok(None),
        },
        value => value,
    };
    Ok(value
        .is_object()
        .then(|| serde_json::from_value(value).ok())
        .flatten())
}

/// Largest payload read from stdin. `lastUserInput` can be large; unknown fields are skipped
/// while streaming, so this bounds the work done, not memory held.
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
    let mut reader = std::io::BufReader::new(reader.take(MAX_INPUT_BYTES));
    skip_byte_order_mark(&mut reader).map_err(serde_json::Error::io)?;
    Ok(serde_json::from_reader(reader)?)
}

/// Some writers (for example .NET's redirected stdin) start the stream with a UTF-8 byte order
/// mark, which is not valid JSON. Skips it if present.
fn skip_byte_order_mark(reader: &mut impl std::io::BufRead) -> std::io::Result<()> {
    const BOM: &[u8] = b"\xEF\xBB\xBF";
    let mut seen = 0;
    while seen < BOM.len() {
        let buffer = reader.fill_buf()?;
        let Some(&byte) = buffer.first() else {
            return Ok(());
        };
        if byte != BOM[seen] {
            // Only a partial prefix was consumed if the stream starts with EF but is not a
            // BOM; that input is not valid JSON either way.
            return Ok(());
        }
        reader.consume(1);
        seen += 1;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_metadata_and_skips_content() {
        let input = parse(
            br#"{
                "conversationId": "c-1",
                "hookEventName": "PreToolUse",
                "workspacePaths": ["C:\\work\\demo", 7],
                "cwd": "C:\\work\\demo",
                "modelName": "gemini-3.6-flash-medium",
                "lastUserInput": "PRIVATE prompt",
                "transcriptPath": "C:\\Users\\dev\\transcript.jsonl",
                "stepIdx": "4",
                "toolCall": {
                    "id": "call-1",
                    "name": "write_file",
                    "args": { "Path": "C:\\work\\demo\\a.txt", "Content": "SECRET body" }
                }
            }"# as &[u8],
        )
        .expect("parse");
        assert_eq!(input.conversation_id.as_deref(), Some("c-1"));
        assert_eq!(input.workspace_paths, ["C:\\work\\demo"]);
        assert_eq!(input.step_idx, Some(4));
        let call = input.tool_call.clone().expect("tool call");
        assert_eq!(call.name.as_deref(), Some("write_file"));
        assert_eq!(
            call.args.expect("args").path.as_deref(),
            Some("C:\\work\\demo\\a.txt")
        );
        let debug = format!("{input:?}");
        for marker in ["SECRET", "PRIVATE", "transcript"] {
            assert!(!debug.contains(marker), "{marker}");
        }
    }

    #[test]
    fn errors_are_reduced_to_a_flag() {
        let failed = parse(br#"{"error":"exit status 1: SECRET output"}"# as &[u8]).expect("parse");
        assert!(failed.has_error);
        assert!(!format!("{failed:?}").contains("SECRET"));
        for ok in [
            &br#"{"error":""}"#[..],
            br#"{"error":"  "}"#,
            br#"{}"#,
            br#"{"error":null}"#,
        ] {
            assert!(!parse(ok).expect("parse").has_error);
        }
    }

    #[test]
    fn accepts_protobuf_json_variants() {
        let input = parse(
            br#"{"invocationNum":"2","toolCall":{"id":17,"name":"read_file","args":"{\"Path\":\"/a/b.rs\"}"}}"#
                as &[u8],
        )
        .expect("parse");
        assert_eq!(input.invocation_num, Some(2));
        let call = input.tool_call.expect("tool call");
        assert_eq!(call.id.as_deref(), Some("17"));
        assert_eq!(call.args.expect("args").path.as_deref(), Some("/a/b.rs"));
    }

    #[test]
    fn unexpected_types_become_none() {
        let input = parse(
            br#"{"hookEventName":"Stop","conversationId":42,"workspacePaths":"C:\\x","toolCall":"text","stepIdx":-1,"terminationReason":{}}"#
                as &[u8],
        )
        .expect("parse");
        assert_eq!(input.hook_event_name.as_deref(), Some("Stop"));
        assert_eq!(input.conversation_id, None);
        assert!(input.workspace_paths.is_empty());
        assert_eq!(input.tool_call, None);
        assert_eq!(input.step_idx, None);
        assert_eq!(input.termination_reason, None);
    }

    #[test]
    fn accepts_a_leading_byte_order_mark() {
        let input = parse(&b"\xEF\xBB\xBF{\"hookEventName\":\"Stop\"}"[..]).expect("parse");
        assert_eq!(input.hook_event_name.as_deref(), Some("Stop"));
        assert!(parse(&b"\xEF\xBB\xBF"[..]).is_err());
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse(b"\"text\"" as &[u8]).is_err());
        assert!(parse(b"not json" as &[u8]).is_err());
        assert!(parse(b"" as &[u8]).is_err());
    }
}
