//! Turns a validated [`AgentEvent`] into the canonical form the engine stores.
//!
//! Validation (`AgentEvent::validate`) rejects events that are wrong. Normalization makes
//! events that are acceptable but inconsistent comparable: surrounding whitespace is removed,
//! empty optional fields become absent, timestamps from a skewed clock are bounded, and the
//! workspace path is mapped to a stable project key.

use devpulse_events::{AgentEvent, AgentKind, EventKind, Outcome};
use devpulse_storage::NewEvent;

/// Events stamped further in the future than this are treated as "now". A far-future
/// timestamp would otherwise make every later event look stale and freeze the session state.
pub const MAX_CLOCK_SKEW_MS: i64 = 5 * 60 * 1000;

/// An event in canonical form, ready for the session state machine and storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedEvent {
    pub agent: AgentKind,
    pub event_id: String,
    pub session_id: String,
    pub kind: EventKind,
    pub occurred_at_ms: i64,
    pub received_at_ms: i64,
    pub workspace: Option<String>,
    pub project: Option<ProjectKey>,
    pub tool_name: Option<String>,
    pub summary: Option<String>,
    pub outcome: Option<Outcome>,
}

impl NormalizedEvent {
    pub(crate) fn to_new_event(&self) -> NewEvent {
        NewEvent {
            agent: self.agent,
            event_id: self.event_id.clone(),
            session_id: self.session_id.clone(),
            kind: self.kind,
            occurred_at_ms: self.occurred_at_ms,
            received_at_ms: self.received_at_ms,
            tool_name: self.tool_name.clone(),
            summary: self.summary.clone(),
            outcome: self.outcome,
        }
    }
}

/// Identifies a project (workspace directory) independently of how a path was spelled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectKey {
    /// Matching key: `/` separators, no trailing separator, lowercase for Windows paths.
    pub key: String,
    /// The path as reported, without trailing separators, for display.
    pub path: String,
    /// Last path component, used as the project's display name.
    pub name: String,
}

impl ProjectKey {
    /// Derives the project key for a workspace path. Returns `None` for blank paths.
    #[must_use]
    pub fn from_workspace(workspace: &str) -> Option<Self> {
        let trimmed = workspace.trim();
        // Keep a lone root ("/" or "C:\") intact; strip trailing separators otherwise.
        // Separators are ASCII, so these byte offsets are character boundaries.
        let stripped = trimmed.trim_end_matches(['/', '\\']);
        let path = if stripped.is_empty() {
            trimmed.get(..1).unwrap_or_default()
        } else if is_drive_only(stripped) && trimmed.len() > stripped.len() {
            &trimmed[..=stripped.len()]
        } else {
            stripped
        };
        if path.is_empty() {
            return None;
        }
        let unified = path.replace('\\', "/");
        // NTFS paths are case-insensitive: `C:\Work` and `c:\work` are the same project.
        // Other paths (Linux, macOS, WSL mounts) keep their case.
        let key = if is_windows_path(&unified) {
            unified.to_lowercase()
        } else {
            unified.clone()
        };
        let name = unified
            .rsplit('/')
            .find(|segment| !segment.is_empty())
            .unwrap_or(path)
            .to_owned();
        Some(Self {
            key,
            path: path.to_owned(),
            name,
        })
    }
}

fn is_drive_only(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// `C:/…` drive paths and `//server/share` UNC paths (after separator unification).
fn is_windows_path(unified: &str) -> bool {
    let bytes = unified.as_bytes();
    (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
        || unified.starts_with("//")
}

/// Normalizes a validated event received at `received_at_ms`.
#[must_use]
pub fn normalize(event: AgentEvent, received_at_ms: i64) -> NormalizedEvent {
    let occurred_at_ms = if event.occurred_at_ms > received_at_ms.saturating_add(MAX_CLOCK_SKEW_MS)
    {
        received_at_ms
    } else {
        event.occurred_at_ms
    };
    let workspace = non_blank(event.workspace);
    let project = workspace.as_deref().and_then(ProjectKey::from_workspace);
    NormalizedEvent {
        agent: event.agent,
        event_id: event.event_id.trim().to_owned(),
        session_id: event.session_id.trim().to_owned(),
        kind: event.kind,
        occurred_at_ms,
        received_at_ms,
        workspace: project.as_ref().map(|p| p.path.clone()),
        project,
        tool_name: non_blank(event.tool_name),
        summary: non_blank(event.summary),
        outcome: event.outcome,
    }
}

fn non_blank(value: Option<String>) -> Option<String> {
    value.and_then(|v| {
        let trimmed = v.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    })
}

#[cfg(test)]
mod tests {
    use devpulse_events::SCHEMA_VERSION;

    use super::*;

    fn event() -> AgentEvent {
        AgentEvent {
            schema_version: SCHEMA_VERSION,
            event_id: "  evt-1 ".into(),
            agent: AgentKind::Antigravity,
            session_id: " s1".into(),
            kind: EventKind::ActivityStarted,
            occurred_at_ms: 1_000,
            workspace: Some(" C:\\Work\\Demo\\ ".into()),
            tool_name: Some("  ".into()),
            summary: Some(" Editing files \n".into()),
            outcome: None,
        }
    }

    #[test]
    fn trims_fields_and_drops_blank_optionals() {
        let normalized = normalize(event(), 2_000);
        assert_eq!(normalized.event_id, "evt-1");
        assert_eq!(normalized.session_id, "s1");
        assert_eq!(normalized.tool_name, None);
        assert_eq!(normalized.summary.as_deref(), Some("Editing files"));
        assert_eq!(normalized.workspace.as_deref(), Some("C:\\Work\\Demo"));
        assert_eq!(normalized.occurred_at_ms, 1_000);
        assert_eq!(normalized.received_at_ms, 2_000);
    }

    #[test]
    fn bounds_future_timestamps() {
        let mut future = event();
        future.occurred_at_ms = 10_000 + MAX_CLOCK_SKEW_MS + 1;
        assert_eq!(normalize(future, 10_000).occurred_at_ms, 10_000);

        let mut within_skew = event();
        within_skew.occurred_at_ms = 10_000 + MAX_CLOCK_SKEW_MS;
        assert_eq!(
            normalize(within_skew, 10_000).occurred_at_ms,
            10_000 + MAX_CLOCK_SKEW_MS
        );
    }

    #[test]
    fn windows_paths_match_regardless_of_case_and_separators() {
        let a = ProjectKey::from_workspace("C:\\Work\\Demo\\").expect("key");
        let b = ProjectKey::from_workspace("c:/work/demo").expect("key");
        assert_eq!(a.key, b.key);
        assert_eq!(a.key, "c:/work/demo");
        assert_eq!(a.name, "Demo");
        assert_eq!(a.path, "C:\\Work\\Demo");

        let unc = ProjectKey::from_workspace("\\\\Server\\Share\\Repo").expect("key");
        assert_eq!(unc.key, "//server/share/repo");
        assert_eq!(unc.name, "Repo");
    }

    #[test]
    fn posix_paths_keep_their_case() {
        let a = ProjectKey::from_workspace("/home/dev/Repo/").expect("key");
        let b = ProjectKey::from_workspace("/home/dev/repo").expect("key");
        assert_ne!(a.key, b.key);
        assert_eq!(a.name, "Repo");
    }

    #[test]
    fn roots_and_blank_paths() {
        assert_eq!(ProjectKey::from_workspace("   "), None);
        let root = ProjectKey::from_workspace("/").expect("key");
        assert_eq!((root.key.as_str(), root.name.as_str()), ("/", "/"));
        let drive = ProjectKey::from_workspace("D:\\").expect("key");
        assert_eq!(drive.key, "d:/");
        assert_eq!(drive.path, "D:\\");
        assert_eq!(drive.name, "D:");
        let bare_drive = ProjectKey::from_workspace("e:").expect("key");
        assert_eq!(
            (bare_drive.key.as_str(), bare_drive.path.as_str()),
            ("e:", "e:")
        );
    }
}
