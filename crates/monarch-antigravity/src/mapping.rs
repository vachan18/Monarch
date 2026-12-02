//! Maps Antigravity hook payloads to normalized [`AgentEvent`]s.
//!
//! | Hook             | Event kind           | Notes                                              |
//! | ---------------- | -------------------- | -------------------------------------------------- |
//! | `SessionStart`   | `session_started`    | summary names the model when known                 |
//! | `PreInvocation`  | `activity_started`   | a model call begins; summary names the model       |
//! | `PostInvocation` | `activity_completed` | `outcome: success`                                 |
//! | `PreToolUse`     | `activity_started`   | `toolName`, safe description of the target         |
//! | `PostToolUse`    | `activity_completed` | `outcome: failure` when `error` is set (text unread) |
//! | `Stop`           | `task_completed`     | the turn ended normally or was canceled            |
//! | `Stop`           | `agent_error`        | `ERROR`, a set `error`, or an invocation/token limit |
//!
//! The session id is the `conversationId`. The workspace is the `workspacePaths` entry that
//! contains `cwd`, else the first workspace path, else `cwd`, so events from a multi-root
//! window are attributed to the project the agent works in.
//!
//! Not reported, because Antigravity exposes no hook for them: permission prompts (Monarch
//! never infers one from `PreToolUse`) and the end of a conversation (`Stop` ends a turn; the
//! conversation can continue). No progress is estimated from `stepIdx` or `invocationNum`.

use monarch_events::{
    AgentEvent, AgentKind, EventKind, MAX_ID_LEN, MAX_TOOL_NAME_LEN, MAX_WORKSPACE_LEN, Outcome,
    SCHEMA_VERSION,
};
use monarch_hook_runtime::redact::Redactor;
use monarch_hook_runtime::text::{
    MAX_SUMMARY_CHARS, detail, file_name, single_line, truncate_chars, url_host,
};

use crate::payload::{HookInput, ToolArgs};

/// Longest model name shown in a summary.
const MAX_MODEL_CHARS: usize = 60;

/// Environment and identity inputs to the mapping, injected for deterministic tests.
#[derive(Debug, Clone)]
pub struct MappingContext {
    /// When the hook fired, in Unix epoch milliseconds.
    pub now_ms: i64,
    /// Identifier used for events without a natural one (hex, 32 characters).
    pub random_id: String,
    pub redactor: Redactor,
}

/// Maps one hook payload, or returns `None` for unknown hooks and payloads without a usable
/// conversation id.
#[must_use]
pub fn map_hook(input: &HookInput, ctx: &MappingContext) -> Option<AgentEvent> {
    let session_id = single_line(input.conversation_id.as_deref()?, MAX_ID_LEN)?;
    let hook = input.hook_event_name.as_deref()?;
    let call = input.tool_call.as_ref();
    let tool_name = call
        .and_then(|call| call.name.as_deref())
        .and_then(|name| single_line(name, MAX_TOOL_NAME_LEN));
    let model = || {
        input
            .model_name
            .as_deref()
            .and_then(|name| detail(name, &ctx.redactor))
            .map(|name| truncate_chars(&name, MAX_MODEL_CHARS))
    };
    let tool = || {
        describe_tool(
            tool_name.as_deref(),
            call.and_then(|call| call.args.as_ref()),
            ctx,
        )
    };

    let (kind, summary, outcome, event_id, with_tool) = match hook {
        "SessionStart" => (
            EventKind::SessionStarted,
            Some(match model() {
                Some(model) => format!("Session started ({model})"),
                None => "Session started".to_owned(),
            }),
            None,
            None,
            false,
        ),
        "PreInvocation" => (
            EventKind::ActivityStarted,
            Some(match model() {
                Some(model) => format!("Calling {model}"),
                None => "Calling the model".to_owned(),
            }),
            None,
            None,
            false,
        ),
        "PostInvocation" => (
            EventKind::ActivityCompleted,
            Some("Model responded".to_owned()),
            Some(Outcome::Success),
            None,
            false,
        ),
        "PreToolUse" => (
            EventKind::ActivityStarted,
            tool(),
            None,
            tool_event_id("pre", &session_id, input),
            true,
        ),
        "PostToolUse" => {
            let (summary, outcome) = if input.has_error {
                let summary = match tool() {
                    Some(description) => format!("Failed: {description}"),
                    None => "Failed".to_owned(),
                };
                (Some(summary), Outcome::Failure)
            } else {
                (tool(), Outcome::Success)
            };
            (
                EventKind::ActivityCompleted,
                summary,
                Some(outcome),
                tool_event_id("post", &session_id, input),
                true,
            )
        }
        "Stop" => {
            let (kind, summary) = stop(input);
            (kind, Some(summary.to_owned()), None, None, false)
        }
        _ => return None,
    };

    Some(AgentEvent {
        schema_version: SCHEMA_VERSION,
        event_id: event_id.unwrap_or_else(|| ctx.random_id.clone()),
        agent: AgentKind::Antigravity,
        session_id,
        kind,
        occurred_at_ms: ctx.now_ms,
        workspace: workspace(input),
        tool_name: if with_tool { tool_name } else { None },
        summary: summary.map(|s| truncate_chars(&s, MAX_SUMMARY_CHARS)),
        outcome,
    })
}

/// How a turn ended. `terminationReason` values are the documented ones; anything else is a
/// normal end unless `error` is set.
fn stop(input: &HookInput) -> (EventKind, &'static str) {
    match input.termination_reason.as_deref() {
        Some("USER_CANCELED") => (EventKind::TaskCompleted, "Canceled"),
        Some("ERROR") => (EventKind::AgentError, "Stopped by an error"),
        Some("MAX_INVOCATIONS" | "MAX_FORCED_INVOCATIONS") => {
            (EventKind::AgentError, "Stopped: model call limit reached")
        }
        Some("MAX_TOKEN_BUDGET_EXCEEDED") => {
            (EventKind::AgentError, "Stopped: token budget exceeded")
        }
        _ if input.has_error => (EventKind::AgentError, "Stopped by an error"),
        _ => (EventKind::TaskCompleted, "Finished responding"),
    }
}

/// Deterministic ids for tool events, so a hook that runs twice for the same call (for example
/// configured both globally and in the workspace) is stored once. `toolCall.id` is only known
/// to be unique within a conversation, so the conversation id is part of the event id. Falls
/// back to a random id when the tool call id is missing or the result is too long.
fn tool_event_id(prefix: &str, session_id: &str, input: &HookInput) -> Option<String> {
    let id = input.tool_call.as_ref()?.id.as_deref()?.trim();
    let event_id = format!("ag-{prefix}-{session_id}-{id}");
    (!id.is_empty() && event_id.len() <= MAX_ID_LEN && !event_id.chars().any(char::is_control))
        .then_some(event_id)
}

/// The project folder of the event; see the module documentation.
fn workspace(input: &HookInput) -> Option<String> {
    let roots: Vec<String> = input
        .workspace_paths
        .iter()
        .filter_map(|path| single_line(path, MAX_WORKSPACE_LEN))
        .collect();
    let cwd = input
        .cwd
        .as_deref()
        .and_then(|dir| single_line(dir, MAX_WORKSPACE_LEN));
    if let Some(cwd) = &cwd
        && let Some(root) = roots
            .iter()
            .filter(|root| is_within(cwd, root))
            // The innermost root wins when workspace folders are nested.
            .max_by_key(|root| root.len())
    {
        return Some(root.clone());
    }
    roots.into_iter().next().or(cwd)
}

/// Whether `path` is `root` or inside it. Separators and letter case are ignored (Windows).
fn is_within(path: &str, root: &str) -> bool {
    let normalize = |value: &str| {
        value
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_lowercase()
    };
    let (path, root) = (normalize(path), normalize(root));
    !root.is_empty()
        && (path == root
            || path
                .strip_prefix(&root)
                .is_some_and(|rest| rest.starts_with('/')))
}

/// A short, redacted description of what a tool call works on. Never includes file contents,
/// commands or search queries: only the agent's own summary, a file name, a domain or an MCP
/// server and tool name.
fn describe_tool(
    tool_name: Option<&str>,
    args: Option<&ToolArgs>,
    ctx: &MappingContext,
) -> Option<String> {
    let file = || {
        args?
            .path
            .as_deref()
            .and_then(file_name)
            .and_then(|name| detail(&name, &ctx.redactor))
    };
    match tool_name? {
        "read_file" => file().map(|name| format!("Reading {name}")),
        "write_file" => file().map(|name| format!("Writing {name}")),
        "edit_file" => file().map(|name| format!("Editing {name}")),
        "run_command" => args?
            .tool_summary
            .as_deref()
            .and_then(|summary| detail(summary, &ctx.redactor)),
        "search_web" => Some(
            match args
                .and_then(|args| args.domain.as_deref())
                .and_then(|domain| url_host(&format!("https://{}", domain.trim())))
            {
                Some(domain) => format!("Searching {domain}"),
                None => "Searching the web".to_owned(),
            },
        ),
        "call_mcp_tool" => {
            let args = args?;
            let server = args.server_name.as_deref().and_then(identifier);
            let tool = args.tool_name.as_deref().and_then(identifier);
            match (server, tool) {
                (Some(server), Some(tool)) => Some(format!("MCP: {server}/{tool}")),
                (Some(server), None) => Some(format!("MCP: {server}")),
                _ => None,
            }
        }
        "invoke_subagent" => Some("Running a subagent".to_owned()),
        "ask_question" => Some("Asking you a question".to_owned()),
        "generate_image" => Some("Generating an image".to_owned()),
        _ => None,
    }
}

/// An MCP server or tool name: a plain identifier, never free text.
fn identifier(value: &str) -> Option<String> {
    let value = value.trim();
    ((1..=64).contains(&value.len())
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')))
    .then(|| value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::payload::ToolCall;

    fn ctx() -> MappingContext {
        MappingContext {
            now_ms: 1_764_547_200_000,
            random_id: "0123456789abcdef0123456789abcdef".to_owned(),
            redactor: Redactor::default(),
        }
    }

    fn input(hook: &str) -> HookInput {
        HookInput {
            hook_event_name: Some(hook.to_owned()),
            conversation_id: Some("conv-1".to_owned()),
            workspace_paths: vec!["C:\\work\\demo".to_owned()],
            cwd: Some("C:\\work\\demo".to_owned()),
            ..HookInput::default()
        }
    }

    fn tool(hook: &str, name: &str, args: ToolArgs) -> HookInput {
        HookInput {
            tool_call: Some(ToolCall {
                id: Some("call-1".to_owned()),
                name: Some(name.to_owned()),
                args: Some(args),
            }),
            ..input(hook)
        }
    }

    fn path(value: &str) -> ToolArgs {
        ToolArgs {
            path: Some(value.to_owned()),
            ..ToolArgs::default()
        }
    }

    #[test]
    fn requires_a_conversation_id_and_a_known_hook() {
        let mut no_id = input("Stop");
        no_id.conversation_id = None;
        assert_eq!(map_hook(&no_id, &ctx()), None);
        let mut blank = input("Stop");
        blank.conversation_id = Some(" ".to_owned());
        assert_eq!(map_hook(&blank, &ctx()), None);
        // Claude Code hook names that Antigravity does not have are not recognized.
        for hook in [
            "SessionEnd",
            "PermissionRequest",
            "Notification",
            "UserPromptSubmit",
        ] {
            assert_eq!(map_hook(&input(hook), &ctx()), None, "{hook}");
        }
    }

    #[test]
    fn every_documented_hook_maps_to_a_valid_event() {
        for (hook, kind) in [
            ("SessionStart", EventKind::SessionStarted),
            ("PreInvocation", EventKind::ActivityStarted),
            ("PostInvocation", EventKind::ActivityCompleted),
            ("PreToolUse", EventKind::ActivityStarted),
            ("PostToolUse", EventKind::ActivityCompleted),
            ("Stop", EventKind::TaskCompleted),
        ] {
            let event = map_hook(&input(hook), &ctx()).unwrap_or_else(|| panic!("{hook}"));
            assert_eq!(event.validate(), Ok(()), "{hook}");
            assert_eq!(event.kind, kind, "{hook}");
            assert_eq!(event.agent, AgentKind::Antigravity);
            assert_eq!(event.session_id, "conv-1");
            assert_eq!(event.workspace.as_deref(), Some("C:\\work\\demo"));
        }
    }

    #[test]
    fn model_name_is_captured_in_summaries() {
        let mut start = input("SessionStart");
        start.model_name = Some("gemini-3.6-flash-medium".to_owned());
        assert_eq!(
            map_hook(&start, &ctx()).expect("event").summary.as_deref(),
            Some("Session started (gemini-3.6-flash-medium)")
        );
        let mut call = input("PreInvocation");
        call.model_name = Some("gemini-3.6-flash-medium".to_owned());
        assert_eq!(
            map_hook(&call, &ctx()).expect("event").summary.as_deref(),
            Some("Calling gemini-3.6-flash-medium")
        );
        call.model_name = Some("   ".to_owned());
        assert_eq!(
            map_hook(&call, &ctx()).expect("event").summary.as_deref(),
            Some("Calling the model")
        );
    }

    #[test]
    fn chooses_the_workspace_that_contains_cwd() {
        let mut multi = input("Stop");
        multi.workspace_paths = vec![
            "C:\\work\\api".to_owned(),
            "c:/work/web".to_owned(),
            "C:\\work\\web\\packages\\ui".to_owned(),
        ];
        multi.cwd = Some("C:\\Work\\Web\\src".to_owned());
        assert_eq!(workspace(&multi).as_deref(), Some("c:/work/web"));
        multi.cwd = Some("C:\\work\\web\\packages\\ui\\src".to_owned());
        assert_eq!(
            workspace(&multi).as_deref(),
            Some("C:\\work\\web\\packages\\ui")
        );
        // A sibling with a common prefix is not inside.
        multi.cwd = Some("C:\\work\\api-v2".to_owned());
        assert_eq!(workspace(&multi).as_deref(), Some("C:\\work\\api"));
        // No workspace: cwd, then nothing.
        multi.workspace_paths.clear();
        assert_eq!(workspace(&multi).as_deref(), Some("C:\\work\\api-v2"));
        multi.cwd = Some(String::new());
        assert_eq!(workspace(&multi), None);
    }

    #[test]
    fn tool_events_use_conversation_scoped_ids() {
        let pre = map_hook(&tool("PreToolUse", "read_file", path("a.rs")), &ctx()).expect("pre");
        assert_eq!(pre.event_id, "ag-pre-conv-1-call-1");
        let post = map_hook(&tool("PostToolUse", "read_file", path("a.rs")), &ctx()).expect("post");
        assert_eq!(post.event_id, "ag-post-conv-1-call-1");

        let mut long = tool("PostToolUse", "read_file", path("a.rs"));
        if let Some(call) = long.tool_call.as_mut() {
            call.id = Some("x".repeat(MAX_ID_LEN));
        }
        assert_eq!(
            map_hook(&long, &ctx()).expect("post").event_id,
            ctx().random_id
        );
    }

    #[test]
    fn describes_tools_without_content() {
        for (name, args, expected) in [
            (
                "read_file",
                path("C:\\work\\demo\\src\\main.rs"),
                Some("Reading main.rs"),
            ),
            (
                "write_file",
                path("/repo/README.md"),
                Some("Writing README.md"),
            ),
            (
                "edit_file",
                path("C:\\work\\demo\\lib.rs"),
                Some("Editing lib.rs"),
            ),
            (
                "run_command",
                ToolArgs {
                    tool_summary: Some("Run unit tests".to_owned()),
                    ..ToolArgs::default()
                },
                Some("Run unit tests"),
            ),
            ("run_command", ToolArgs::default(), None),
            (
                "search_web",
                ToolArgs {
                    domain: Some("Docs.RS".to_owned()),
                    ..ToolArgs::default()
                },
                Some("Searching docs.rs"),
            ),
            ("search_web", ToolArgs::default(), Some("Searching the web")),
            (
                "call_mcp_tool",
                ToolArgs {
                    server_name: Some("github".to_owned()),
                    tool_name: Some("list_issues".to_owned()),
                    ..ToolArgs::default()
                },
                Some("MCP: github/list_issues"),
            ),
            (
                "call_mcp_tool",
                ToolArgs {
                    server_name: Some("free text; with spaces".to_owned()),
                    ..ToolArgs::default()
                },
                None,
            ),
            (
                "invoke_subagent",
                ToolArgs::default(),
                Some("Running a subagent"),
            ),
            ("some_new_tool", path("x.rs"), None),
        ] {
            let event = map_hook(&tool("PreToolUse", name, args), &ctx()).expect("event");
            assert_eq!(event.summary.as_deref(), expected, "{name}");
            assert_eq!(event.tool_name.as_deref(), Some(name));
        }
    }

    #[test]
    fn redacts_and_bounds_summaries() {
        let args = ToolArgs {
            tool_summary: Some(format!(
                "Call API with\napi_key=abcdef123456 {}",
                "x".repeat(500)
            )),
            ..ToolArgs::default()
        };
        let event = map_hook(&tool("PreToolUse", "run_command", args), &ctx()).expect("event");
        let summary = event.summary.as_deref().expect("summary");
        assert!(
            summary.starts_with("Call API with api_key=[REDACTED] x"),
            "{summary}"
        );
        assert!(summary.ends_with('…'));
        assert_eq!(event.validate(), Ok(()));
    }

    #[test]
    fn tool_errors_mark_failures_without_echoing_the_error() {
        let mut failed = tool("PostToolUse", "edit_file", path("C:\\a\\lib.rs"));
        failed.has_error = true;
        let event = map_hook(&failed, &ctx()).expect("event");
        assert_eq!(event.kind, EventKind::ActivityCompleted);
        assert_eq!(event.outcome, Some(Outcome::Failure));
        assert_eq!(event.summary.as_deref(), Some("Failed: Editing lib.rs"));
        assert_eq!(event.tool_name.as_deref(), Some("edit_file"));
    }

    #[test]
    fn stop_reasons() {
        for (reason, has_error, kind, summary) in [
            (None, false, EventKind::TaskCompleted, "Finished responding"),
            (
                Some("NO_TOOL_CALL"),
                false,
                EventKind::TaskCompleted,
                "Finished responding",
            ),
            (
                Some("TERMINAL_STEP_TYPE"),
                false,
                EventKind::TaskCompleted,
                "Finished responding",
            ),
            (
                Some("USER_CANCELED"),
                false,
                EventKind::TaskCompleted,
                "Canceled",
            ),
            (
                Some("ERROR"),
                false,
                EventKind::AgentError,
                "Stopped by an error",
            ),
            (
                Some("NO_TOOL_CALL"),
                true,
                EventKind::AgentError,
                "Stopped by an error",
            ),
            (
                Some("MAX_INVOCATIONS"),
                false,
                EventKind::AgentError,
                "Stopped: model call limit reached",
            ),
            (
                Some("MAX_TOKEN_BUDGET_EXCEEDED"),
                false,
                EventKind::AgentError,
                "Stopped: token budget exceeded",
            ),
            (
                Some("SOMETHING_NEW"),
                false,
                EventKind::TaskCompleted,
                "Finished responding",
            ),
        ] {
            let mut stop = input("Stop");
            stop.termination_reason = reason.map(str::to_owned);
            stop.has_error = has_error;
            let event = map_hook(&stop, &ctx()).expect("event");
            assert_eq!(
                (event.kind, event.summary.as_deref()),
                (kind, Some(summary)),
                "{reason:?}"
            );
        }
    }
}
