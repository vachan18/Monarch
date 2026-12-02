//! Maps Claude Code hook payloads to normalized [`AgentEvent`]s.
//!
//! | Hook                  | Event kind            | Notes                                         |
//! | --------------------- | --------------------- | --------------------------------------------- |
//! | `SessionStart`        | `session_started`     | summary from `source` (started, resumed, …)   |
//! | `UserPromptSubmit`    | `activity_started`    | the prompt text is never read                 |
//! | `PreToolUse`          | `activity_started`    | `toolName`, safe description of the target    |
//! | `PostToolUse`         | `activity_completed`  | `outcome: success`                            |
//! | `PostToolUseFailure`  | `activity_completed`  | `outcome: failure` (error text is not read)   |
//! | `PermissionRequest`   | `permission_required` | Monarch never answers it                      |
//! | `Notification`        | `permission_required` | only types that wait for the user (see below) |
//! | `Stop`                | `task_completed`      | Claude finished responding                    |
//! | `StopFailure`         | `agent_error`         | summary from the error type                   |
//! | `TaskCompleted`       | `activity_completed`  | a task-list item; the turn may continue       |
//! | `SessionEnd`          | `session_ended`       | summary from `reason`                         |
//!
//! Other hooks and notification types are ignored. `permission_prompt` notifications are
//! skipped because `PermissionRequest` already reports the same prompt, and `idle_prompt`
//! means Claude finished and is idle, which `Stop` already reported.

use monarch_events::{
    AgentEvent, AgentKind, EventKind, MAX_ID_LEN, MAX_SUMMARY_LEN, MAX_TOOL_NAME_LEN,
    MAX_WORKSPACE_LEN, Outcome, SCHEMA_VERSION,
};

use crate::payload::{HookInput, ToolInput};
use crate::redact::Redactor;

/// Summaries are short labels for the timeline and widget.
pub const MAX_SUMMARY_CHARS: usize = 160;
/// Free-text parts inside a summary (a description, a task title) are shorter still.
const MAX_DETAIL_CHARS: usize = 120;

/// Environment and identity inputs to the mapping, injected for deterministic tests.
#[derive(Debug, Clone)]
pub struct MappingContext {
    /// When the hook fired, in Unix epoch milliseconds.
    pub now_ms: i64,
    /// `CLAUDE_PROJECT_DIR`: the project root where the session started. Preferred over
    /// `cwd`, which follows `cd` commands.
    pub project_dir: Option<String>,
    /// Identifier used for events without a natural one (hex, 32 characters).
    pub random_id: String,
    pub redactor: Redactor,
}

/// Maps one hook payload, or returns `None` for hooks and notification types Monarch does not
/// report, and for payloads without a usable session id.
#[must_use]
pub fn map_hook(input: &HookInput, ctx: &MappingContext) -> Option<AgentEvent> {
    let session_id = single_line(input.session_id.as_deref()?, MAX_ID_LEN)?;
    let hook = input.hook_event_name.as_deref()?;
    let tool_name = input
        .tool_name
        .as_deref()
        .and_then(|name| single_line(name, MAX_TOOL_NAME_LEN));
    let tool = || describe_tool(tool_name.as_deref(), input.tool_input.as_ref(), ctx);

    let (kind, summary, outcome, event_id, with_tool) = match hook {
        "SessionStart" => {
            let summary = match input.source.as_deref() {
                Some("resume") => "Session resumed",
                Some("clear") => "Session cleared",
                Some("compact") => "Session compacted",
                Some("fork") => "Session forked",
                _ => "Session started",
            };
            (
                EventKind::SessionStarted,
                Some(summary.to_owned()),
                None,
                None,
                false,
            )
        }
        "UserPromptSubmit" => (
            EventKind::ActivityStarted,
            Some("Prompt submitted".to_owned()),
            None,
            None,
            false,
        ),
        "PreToolUse" => (
            EventKind::ActivityStarted,
            tool(),
            None,
            tool_event_id("pre", input),
            true,
        ),
        "PostToolUse" => (
            EventKind::ActivityCompleted,
            tool(),
            Some(Outcome::Success),
            tool_event_id("post", input),
            true,
        ),
        "PostToolUseFailure" => {
            let summary = if input.is_interrupt == Some(true) {
                "Interrupted".to_owned()
            } else {
                match tool() {
                    Some(description) => format!("Failed: {description}"),
                    None => "Failed".to_owned(),
                }
            };
            (
                EventKind::ActivityCompleted,
                Some(summary),
                Some(Outcome::Failure),
                tool_event_id("post", input),
                true,
            )
        }
        "PermissionRequest" => {
            let summary = match (tool(), tool_name.as_deref()) {
                (Some(description), _) => format!("Needs permission: {description}"),
                (None, Some(name)) => format!("Needs permission to use {name}"),
                (None, None) => "Needs permission".to_owned(),
            };
            (
                EventKind::PermissionRequired,
                Some(summary),
                None,
                None,
                true,
            )
        }
        "Notification" => match input.notification_type.as_deref()? {
            "elicitation_dialog" | "elicitation_url_dialog" | "agent_needs_input" => (
                EventKind::PermissionRequired,
                Some("Waiting for your input".to_owned()),
                None,
                None,
                false,
            ),
            _ => return None,
        },
        "Stop" => (
            EventKind::TaskCompleted,
            Some("Finished responding".to_owned()),
            None,
            None,
            false,
        ),
        "StopFailure" => (
            EventKind::AgentError,
            Some(stop_failure_summary(input.error.as_deref())),
            None,
            None,
            false,
        ),
        "TaskCompleted" => {
            let summary = match input.task_subject.as_deref().and_then(|s| detail(s, ctx)) {
                Some(subject) => format!("Task completed: {subject}"),
                None => "Task completed".to_owned(),
            };
            (
                EventKind::ActivityCompleted,
                Some(summary),
                Some(Outcome::Success),
                None,
                false,
            )
        }
        "SessionEnd" => {
            let summary = match input.reason.as_deref() {
                Some("clear") => "Session cleared",
                Some("logout") => "Logged out",
                Some("prompt_input_exit") => "Session exited",
                Some("resume") => "Switched to another session",
                _ => "Session ended",
            };
            (
                EventKind::SessionEnded,
                Some(summary.to_owned()),
                None,
                None,
                false,
            )
        }
        _ => return None,
    };

    let workspace = ctx
        .project_dir
        .as_deref()
        .and_then(|dir| single_line(dir, MAX_WORKSPACE_LEN))
        .or_else(|| {
            input
                .cwd
                .as_deref()
                .and_then(|dir| single_line(dir, MAX_WORKSPACE_LEN))
        });

    Some(AgentEvent {
        schema_version: SCHEMA_VERSION,
        event_id: event_id.unwrap_or_else(|| ctx.random_id.clone()),
        agent: AgentKind::ClaudeCode,
        session_id,
        kind,
        occurred_at_ms: ctx.now_ms,
        workspace,
        tool_name: if with_tool { tool_name } else { None },
        summary: summary.map(|s| truncate_chars(&s, MAX_SUMMARY_CHARS)),
        outcome,
    })
}

/// Deterministic ids for tool events, so a hook that runs twice for the same call is stored
/// once. Falls back to a random id when `tool_use_id` is missing or unusable.
fn tool_event_id(prefix: &str, input: &HookInput) -> Option<String> {
    let id = input.tool_use_id.as_deref()?.trim();
    let event_id = format!("{prefix}-{id}");
    (!id.is_empty() && event_id.len() <= MAX_ID_LEN && !event_id.chars().any(char::is_control))
        .then_some(event_id)
}

/// A short, redacted description of what a tool call works on. Never includes file contents,
/// commands or search patterns: only Claude's own description, a file name or a host name.
fn describe_tool(
    tool_name: Option<&str>,
    input: Option<&ToolInput>,
    ctx: &MappingContext,
) -> Option<String> {
    let input = input?;
    let file = || {
        input
            .file_path
            .as_deref()
            .or(input.notebook_path.as_deref())
            .and_then(file_name)
            .and_then(|name| detail(&name, ctx))
    };
    match tool_name? {
        "Bash" | "PowerShell" => input.description.as_deref().and_then(|d| detail(d, ctx)),
        "Read" => file().map(|name| format!("Reading {name}")),
        "Write" => file().map(|name| format!("Writing {name}")),
        "Edit" | "MultiEdit" | "NotebookEdit" => file().map(|name| format!("Editing {name}")),
        "WebFetch" => input
            .url
            .as_deref()
            .and_then(url_host)
            .map(|host| format!("Fetching {host}")),
        "Agent" | "Task" => input
            .description
            .as_deref()
            .and_then(|d| detail(d, ctx))
            .or_else(|| input.subagent_type.as_deref().and_then(|t| detail(t, ctx)))
            .map(|d| format!("Subagent: {d}")),
        _ => None,
    }
}

fn stop_failure_summary(error: Option<&str>) -> String {
    match error {
        Some("rate_limit") => "Stopped: rate limit reached".to_owned(),
        Some("authentication_failed") => "Stopped: authentication failed".to_owned(),
        Some("billing_error") => "Stopped: billing error".to_owned(),
        Some("server_error") => "Stopped: API server error".to_owned(),
        Some("max_output_tokens") => "Stopped: output token limit reached".to_owned(),
        Some("model_not_found") => "Stopped: model not found".to_owned(),
        Some("invalid_request") => "Stopped: invalid API request".to_owned(),
        Some("account_on_hold") => "Stopped: account on hold".to_owned(),
        Some("oauth_org_not_allowed") => "Stopped: organization not allowed".to_owned(),
        Some("cloud_credential_error") => "Stopped: cloud credential error".to_owned(),
        // Only a plain identifier is echoed; anything else could be free text.
        Some(other)
            if (1..=40).contains(&other.len())
                && other.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                && other != "unknown" =>
        {
            format!("Stopped by an API error ({other})")
        }
        _ => "Stopped by an API error".to_owned(),
    }
}

/// Redacted, single-line, bounded free text; `None` if nothing remains.
fn detail(text: &str, ctx: &MappingContext) -> Option<String> {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let redacted = ctx.redactor.redact(flat.trim());
    let collapsed = redacted.split_whitespace().collect::<Vec<_>>().join(" ");
    (!collapsed.is_empty()).then(|| truncate_chars(&collapsed, MAX_DETAIL_CHARS))
}

/// The last component of a Windows or Unix path.
fn file_name(path: &str) -> Option<String> {
    let name = path.rsplit(['\\', '/']).next()?.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// The host of an `http(s)` URL, without user info or port.
fn url_host(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next()?;
    let host = match host_port.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) => host,
        _ => host_port,
    };
    let valid = !host.is_empty()
        && host.len() <= 253
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '[' | ']' | ':'));
    valid.then(|| host.to_ascii_lowercase())
}

/// A trimmed single-line value that fits `max_bytes`, or `None`.
fn single_line(value: &str, max_bytes: usize) -> Option<String> {
    let value = value.trim();
    (!value.is_empty() && value.len() <= max_bytes && !value.chars().any(char::is_control))
        .then(|| value.to_owned())
}

/// Truncates to `max` characters (and [`MAX_SUMMARY_LEN`] bytes), ending with `…`.
fn truncate_chars(text: &str, max: usize) -> String {
    let fits = text.chars().count() <= max && text.len() <= MAX_SUMMARY_LEN;
    if fits {
        return text.to_owned();
    }
    let mut out = String::new();
    for c in text.chars().take(max.saturating_sub(1)) {
        if out.len() + c.len_utf8() + '…'.len_utf8() > MAX_SUMMARY_LEN {
            break;
        }
        out.push(c);
    }
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> MappingContext {
        MappingContext {
            now_ms: 1_764_547_200_000,
            project_dir: None,
            random_id: "0123456789abcdef0123456789abcdef".to_owned(),
            redactor: Redactor::default(),
        }
    }

    fn input(hook: &str) -> HookInput {
        HookInput {
            hook_event_name: Some(hook.to_owned()),
            session_id: Some("session-1".to_owned()),
            cwd: Some("C:\\work\\demo".to_owned()),
            ..HookInput::default()
        }
    }

    fn tool_input(tool: &str, tool_input: ToolInput) -> HookInput {
        HookInput {
            tool_name: Some(tool.to_owned()),
            tool_use_id: Some("toolu_01".to_owned()),
            tool_input: Some(tool_input),
            ..input("PreToolUse")
        }
    }

    #[test]
    fn requires_a_session_id_and_a_known_hook() {
        let mut no_session = input("Stop");
        no_session.session_id = None;
        assert_eq!(map_hook(&no_session, &ctx()), None);
        let mut blank = input("Stop");
        blank.session_id = Some("  ".to_owned());
        assert_eq!(map_hook(&blank, &ctx()), None);
        assert_eq!(map_hook(&input("PreCompact"), &ctx()), None);
        assert_eq!(map_hook(&HookInput::default(), &ctx()), None);
    }

    #[test]
    fn every_mapped_event_is_valid() {
        for hook in [
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PostToolUse",
            "PostToolUseFailure",
            "PermissionRequest",
            "Stop",
            "StopFailure",
            "TaskCompleted",
            "SessionEnd",
        ] {
            let event = map_hook(&input(hook), &ctx()).unwrap_or_else(|| panic!("{hook}"));
            assert_eq!(event.validate(), Ok(()), "{hook}");
            assert_eq!(event.agent, AgentKind::ClaudeCode);
            assert_eq!(event.session_id, "session-1");
        }
    }

    #[test]
    fn prefers_the_project_dir_over_cwd() {
        let event = map_hook(&input("Stop"), &ctx()).expect("event");
        assert_eq!(event.workspace.as_deref(), Some("C:\\work\\demo"));
        let with_project = MappingContext {
            project_dir: Some("C:\\work".to_owned()),
            ..ctx()
        };
        let event = map_hook(&input("Stop"), &with_project).expect("event");
        assert_eq!(event.workspace.as_deref(), Some("C:\\work"));
    }

    #[test]
    fn tool_events_use_deterministic_ids() {
        let pre = map_hook(&tool_input("Read", ToolInput::default()), &ctx()).expect("pre");
        assert_eq!(pre.event_id, "pre-toolu_01");
        let mut post = tool_input("Read", ToolInput::default());
        post.hook_event_name = Some("PostToolUse".to_owned());
        assert_eq!(
            map_hook(&post, &ctx()).expect("post").event_id,
            "post-toolu_01"
        );
        post.tool_use_id = Some("x".repeat(MAX_ID_LEN));
        assert_eq!(
            map_hook(&post, &ctx()).expect("post").event_id,
            ctx().random_id
        );
    }

    #[test]
    fn describes_tools_without_content() {
        let event = map_hook(
            &tool_input(
                "Write",
                ToolInput {
                    file_path: Some("C:\\work\\demo\\src\\main.rs".to_owned()),
                    ..ToolInput::default()
                },
            ),
            &ctx(),
        )
        .expect("event");
        assert_eq!(event.tool_name.as_deref(), Some("Write"));
        assert_eq!(event.summary.as_deref(), Some("Writing main.rs"));

        let event = map_hook(
            &tool_input(
                "WebFetch",
                ToolInput {
                    url: Some("https://user:pw@Docs.RS:443/serde?q=1".to_owned()),
                    ..ToolInput::default()
                },
            ),
            &ctx(),
        )
        .expect("event");
        assert_eq!(event.summary.as_deref(), Some("Fetching docs.rs"));

        // Unknown tools and commands without a description carry only the tool name.
        let event = map_hook(&tool_input("Bash", ToolInput::default()), &ctx()).expect("event");
        assert_eq!(event.summary, None);
        assert_eq!(event.tool_name.as_deref(), Some("Bash"));
    }

    #[test]
    fn redacts_and_bounds_descriptions() {
        let event = map_hook(
            &tool_input(
                "Bash",
                ToolInput {
                    description: Some(format!(
                        "Call API with\ntoken=abcdef123456 {}",
                        "x".repeat(500)
                    )),
                    ..ToolInput::default()
                },
            ),
            &ctx(),
        )
        .expect("event");
        let summary = event.summary.as_deref().expect("summary");
        assert!(
            summary.starts_with("Call API with token=[REDACTED] x"),
            "{summary}"
        );
        assert!(summary.ends_with('…'));
        assert!(summary.chars().count() <= MAX_DETAIL_CHARS);
        assert_eq!(event.validate(), Ok(()));
    }

    #[test]
    fn failures_and_interrupts() {
        let mut failed = tool_input(
            "Bash",
            ToolInput {
                description: Some("Run tests".to_owned()),
                ..ToolInput::default()
            },
        );
        failed.hook_event_name = Some("PostToolUseFailure".to_owned());
        failed.error = Some("Exit code 1\nsecret output".to_owned());
        let event = map_hook(&failed, &ctx()).expect("event");
        assert_eq!(event.kind, EventKind::ActivityCompleted);
        assert_eq!(event.outcome, Some(Outcome::Failure));
        assert_eq!(event.summary.as_deref(), Some("Failed: Run tests"));

        failed.is_interrupt = Some(true);
        let event = map_hook(&failed, &ctx()).expect("event");
        assert_eq!(event.summary.as_deref(), Some("Interrupted"));
    }

    #[test]
    fn notifications_only_when_waiting_for_the_user() {
        for (kind, expected) in [
            ("elicitation_dialog", true),
            ("agent_needs_input", true),
            ("permission_prompt", false),
            ("idle_prompt", false),
            ("auth_success", false),
        ] {
            let mut notification = input("Notification");
            notification.notification_type = Some(kind.to_owned());
            let event = map_hook(&notification, &ctx());
            assert_eq!(event.is_some(), expected, "{kind}");
            if let Some(event) = event {
                assert_eq!(event.kind, EventKind::PermissionRequired);
            }
        }
    }

    #[test]
    fn stop_failure_never_echoes_free_text() {
        let mut failure = input("StopFailure");
        failure.error = Some("rate_limit".to_owned());
        assert_eq!(
            map_hook(&failure, &ctx())
                .expect("event")
                .summary
                .as_deref(),
            Some("Stopped: rate limit reached")
        );
        failure.error = Some("new_kind".to_owned());
        assert_eq!(
            map_hook(&failure, &ctx())
                .expect("event")
                .summary
                .as_deref(),
            Some("Stopped by an API error (new_kind)")
        );
        failure.error = Some("429 Too Many Requests: key sk-...".to_owned());
        assert_eq!(
            map_hook(&failure, &ctx())
                .expect("event")
                .summary
                .as_deref(),
            Some("Stopped by an API error")
        );
    }

    #[test]
    fn task_completed_keeps_the_session_running() {
        let mut task = input("TaskCompleted");
        task.task_subject = Some("Implement login".to_owned());
        let event = map_hook(&task, &ctx()).expect("event");
        assert_eq!(event.kind, EventKind::ActivityCompleted);
        assert_eq!(
            event.summary.as_deref(),
            Some("Task completed: Implement login")
        );
    }

    #[test]
    fn helpers() {
        assert_eq!(file_name("C:\\a\\b.rs").as_deref(), Some("b.rs"));
        assert_eq!(file_name("/a/b/").as_deref(), None);
        assert_eq!(url_host("http://[::1]:8080/x").as_deref(), Some("[::1]"));
        assert_eq!(url_host("not a url"), None);
        assert_eq!(truncate_chars("héllo", 3), "hé…");
    }
}
