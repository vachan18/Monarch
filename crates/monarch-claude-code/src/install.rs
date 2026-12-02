//! Adds and removes Monarch's hooks in Claude Code's user settings (`~/.claude/settings.json`).
//!
//! Rules:
//!
//! - **Only Monarch's own handlers are touched.** They are recognized by their first argument,
//!   [`crate::HOOK_ARG`]. Other hooks, matcher groups and settings keep their content and
//!   order (`serde_json` is built with `preserve_order`).
//! - **Additive.** Each Monarch handler goes into its own matcher group, appended after the
//!   user's groups. Claude Code runs all matching hooks, so existing hooks keep working.
//! - **Safe writes.** A file that is not valid JSON, or whose `hooks` section has an
//!   unexpected shape, is never rewritten. Before a change, the previous file is copied to
//!   `settings.json.monarch-backup`; the new content is written to a temporary file and
//!   renamed over the original. Nothing is written when nothing changes.
//! - **Exec form, no shell.** The handler runs the Monarch executable directly with an
//!   argument array, so paths need no quoting and nothing is interpreted by a shell.
//! - **Cannot decide anything.** Every handler except `SessionEnd` is `async`: Claude Code
//!   does not wait for it and ignores its output. The hook also never writes to stdout.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::{DATA_DIR_ARG, HOOK_ARG};

/// A Claude Code hook event Monarch subscribes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HookEvent {
    pub name: &'static str,
    /// Run in the background. `SessionEnd` runs synchronously: Claude Code exits right after
    /// it, and the hook finishes in well under its time budget (500 ms connect timeout).
    pub run_async: bool,
    /// Seconds before Claude Code cancels the hook.
    pub timeout_secs: u64,
}

const fn background(name: &'static str) -> HookEvent {
    HookEvent {
        name,
        run_async: true,
        timeout_secs: 30,
    }
}

/// Every event Monarch registers for. See [`crate::mapping`] for what each one becomes.
pub const HOOK_EVENTS: [HookEvent; 11] = [
    background("SessionStart"),
    background("UserPromptSubmit"),
    background("PreToolUse"),
    background("PostToolUse"),
    background("PostToolUseFailure"),
    background("PermissionRequest"),
    background("Notification"),
    background("Stop"),
    background("StopFailure"),
    background("TaskCompleted"),
    HookEvent {
        name: "SessionEnd",
        run_async: false,
        timeout_secs: 5,
    },
];

/// Largest settings file read.
const MAX_SETTINGS_BYTES: u64 = 4 * 1024 * 1024;
const BACKUP_SUFFIX: &str = "monarch-backup";
const TEMP_SUFFIX: &str = "monarch-tmp";

/// Whether Monarch's hooks are present.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallState {
    /// No Monarch handler is present.
    NotInstalled,
    /// Exactly the expected handlers are present.
    Installed,
    /// Some Monarch handlers are present but missing, duplicated or outdated (for example the
    /// executable moved). Installing again repairs them.
    NeedsRepair,
}

#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    #[error("could not access {}: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{} is not valid JSON ({source}); fix or remove it, then try again", path.display())]
    InvalidJson {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("`{0}` in Claude Code settings has an unexpected format; it was not changed")]
    UnexpectedShape(String),
    #[error("{} is larger than expected; it was not changed", .0.display())]
    TooLarge(PathBuf),
    #[error("path is not valid Unicode: {}", .0.display())]
    NonUnicodePath(PathBuf),
}

/// The command Claude Code runs for Monarch's hooks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookCommand {
    exe: String,
    data_dir: String,
}

impl HookCommand {
    /// `exe` is the Monarch executable; `data_dir` its data directory (holding the service file).
    ///
    /// # Errors
    ///
    /// [`InstallError::NonUnicodePath`] if a path cannot be stored in JSON.
    pub fn new(exe: &Path, data_dir: &Path) -> Result<Self, InstallError> {
        let text = |path: &Path| {
            path.to_str()
                .map(str::to_owned)
                .ok_or_else(|| InstallError::NonUnicodePath(path.to_path_buf()))
        };
        Ok(Self {
            exe: text(exe)?,
            data_dir: text(data_dir)?,
        })
    }

    /// The handler object for `event`.
    #[must_use]
    pub fn handler(&self, event: &HookEvent) -> Value {
        let mut handler = json!({
            "type": "command",
            "command": self.exe,
            "args": [HOOK_ARG, DATA_DIR_ARG, self.data_dir],
            "timeout": event.timeout_secs,
        });
        if event.run_async {
            handler["async"] = Value::Bool(true);
        }
        handler
    }
}

/// The user settings file Claude Code reads: `$CLAUDE_CONFIG_DIR/settings.json` when that
/// variable is set, otherwise `~/.claude/settings.json`.
#[must_use]
pub fn settings_path(claude_config_dir: Option<&Path>, home_dir: &Path) -> PathBuf {
    claude_config_dir
        .map_or_else(|| home_dir.join(".claude"), Path::to_path_buf)
        .join("settings.json")
}

/// Whether `handler` is one of Monarch's.
#[must_use]
pub fn is_monarch_handler(handler: &Value) -> bool {
    handler
        .get("args")
        .and_then(Value::as_array)
        .and_then(|args| args.first())
        .and_then(Value::as_str)
        == Some(HOOK_ARG)
}

/// Monarch's handlers in `root`, as `(event name, handler)`.
fn monarch_handlers(root: &Value) -> Vec<(&str, &Value)> {
    let Some(events) = root.get("hooks").and_then(Value::as_object) else {
        return Vec::new();
    };
    events
        .iter()
        .filter_map(|(event, groups)| Some((event.as_str(), groups.as_array()?)))
        .flat_map(|(event, groups)| {
            groups
                .iter()
                .filter_map(|group| group.get("hooks")?.as_array())
                .flatten()
                .filter(|handler| is_monarch_handler(handler))
                .map(move |handler| (event, handler))
        })
        .collect()
}

/// Installation state of a parsed settings document.
#[must_use]
pub fn inspect_value(root: &Value, command: &HookCommand) -> InstallState {
    let ours = monarch_handlers(root);
    if ours.is_empty() {
        return InstallState::NotInstalled;
    }
    let expected = HOOK_EVENTS.iter().all(|event| {
        let mut found = ours.iter().filter(|(name, _)| *name == event.name);
        matches!(
            (found.next(), found.next()),
            (Some((_, handler)), None) if **handler == command.handler(event)
        )
    });
    let unexpected = ours
        .iter()
        .any(|(name, _)| !HOOK_EVENTS.iter().any(|event| event.name == *name));
    if expected && !unexpected {
        InstallState::Installed
    } else {
        InstallState::NeedsRepair
    }
}

/// Removes Monarch's handlers, and only the groups, event lists and `hooks` object that became
/// empty because of it. Returns whether anything changed.
pub fn apply_uninstall(root: &mut Value) -> bool {
    let Some(events) = root.get_mut("hooks").and_then(Value::as_object_mut) else {
        return false;
    };
    let mut changed = false;
    let mut emptied_events = Vec::new();
    for (event, groups) in events.iter_mut() {
        let Some(groups) = groups.as_array_mut() else {
            continue;
        };
        let groups_before = groups.len();
        groups.retain_mut(|group| {
            let Some(handlers) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
                return true;
            };
            let before = handlers.len();
            handlers.retain(|handler| !is_monarch_handler(handler));
            if handlers.len() == before {
                return true;
            }
            changed = true;
            !handlers.is_empty()
        });
        if groups.is_empty() && groups_before > 0 {
            emptied_events.push(event.clone());
        }
    }
    for event in &emptied_events {
        // `shift_remove` keeps the order of the remaining keys.
        events.shift_remove(event);
    }
    if events.is_empty()
        && !emptied_events.is_empty()
        && let Some(object) = root.as_object_mut()
    {
        object.shift_remove("hooks");
    }
    changed
}

/// Installs (or repairs) Monarch's handlers in a parsed settings document.
///
/// # Errors
///
/// [`InstallError::UnexpectedShape`] if the document or its `hooks` section is not shaped as
/// Claude Code documents it. `root` is left unchanged in that case.
pub fn apply_install(root: &mut Value, command: &HookCommand) -> Result<(), InstallError> {
    let object = root
        .as_object()
        .ok_or_else(|| InstallError::UnexpectedShape("settings".to_owned()))?;
    if let Some(hooks) = object.get("hooks") {
        let events = hooks
            .as_object()
            .ok_or_else(|| InstallError::UnexpectedShape("hooks".to_owned()))?;
        for event in HOOK_EVENTS {
            if events
                .get(event.name)
                .is_some_and(|groups| !groups.is_array())
            {
                return Err(InstallError::UnexpectedShape(format!(
                    "hooks.{}",
                    event.name
                )));
            }
        }
    }

    apply_uninstall(root);
    let Some(object) = root.as_object_mut() else {
        return Err(InstallError::UnexpectedShape("settings".to_owned()));
    };
    let hooks = object
        .entry("hooks")
        .or_insert_with(|| Value::Object(Map::new()));
    let Some(events) = hooks.as_object_mut() else {
        return Err(InstallError::UnexpectedShape("hooks".to_owned()));
    };
    for event in HOOK_EVENTS {
        let groups = events
            .entry(event.name)
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Some(groups) = groups.as_array_mut() {
            groups.push(json!({ "hooks": [command.handler(&event)] }));
        }
    }
    Ok(())
}

/// The parsed settings file, or `None` if it does not exist. An empty file counts as `{}`.
///
/// # Errors
///
/// See [`InstallError`].
pub fn read_settings(path: &Path) -> Result<Option<(Vec<u8>, Value)>, InstallError> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(InstallError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let mut bytes = Vec::new();
    file.take(MAX_SETTINGS_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|source| InstallError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    if bytes.len() as u64 > MAX_SETTINGS_BYTES {
        return Err(InstallError::TooLarge(path.to_path_buf()));
    }
    let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let value = if text.iter().all(u8::is_ascii_whitespace) {
        Value::Object(Map::new())
    } else {
        serde_json::from_slice(text).map_err(|source| InstallError::InvalidJson {
            path: path.to_path_buf(),
            source,
        })?
    };
    Ok(Some((bytes, value)))
}

/// Installation state of the settings file and whether `disableAllHooks` is set.
///
/// # Errors
///
/// See [`InstallError`].
pub fn inspect(path: &Path, command: &HookCommand) -> Result<(InstallState, bool), InstallError> {
    Ok(match read_settings(path)? {
        None => (InstallState::NotInstalled, false),
        Some((_, root)) => (
            inspect_value(&root, command),
            root.get("disableAllHooks") == Some(&Value::Bool(true)),
        ),
    })
}

/// Installs or repairs Monarch's hooks. Returns whether the file changed.
///
/// # Errors
///
/// See [`InstallError`]. The file is unchanged on error.
pub fn install(path: &Path, command: &HookCommand) -> Result<bool, InstallError> {
    let existing = read_settings(path)?;
    let (original, mut root) = match existing {
        Some((bytes, root)) => (Some(bytes), root),
        None => (None, Value::Object(Map::new())),
    };
    let before = root.clone();
    apply_install(&mut root, command)?;
    if root == before && original.is_some() {
        return Ok(false);
    }
    write_settings(path, original.as_deref(), &root)?;
    Ok(true)
}

/// Removes Monarch's hooks. Returns whether the file changed.
///
/// # Errors
///
/// See [`InstallError`]. The file is unchanged on error.
pub fn uninstall(path: &Path) -> Result<bool, InstallError> {
    let Some((original, mut root)) = read_settings(path)? else {
        return Ok(false);
    };
    if !apply_uninstall(&mut root) {
        return Ok(false);
    }
    write_settings(path, Some(&original), &root)?;
    Ok(true)
}

fn write_settings(path: &Path, original: Option<&[u8]>, root: &Value) -> Result<(), InstallError> {
    let io_error = |source| InstallError::Io {
        path: path.to_path_buf(),
        source,
    };
    let mut contents =
        serde_json::to_string_pretty(root).map_err(|source| InstallError::InvalidJson {
            path: path.to_path_buf(),
            source,
        })?;
    contents.push('\n');

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(io_error)?;
    }
    if let Some(original) = original {
        fs::write(sibling(path, BACKUP_SUFFIX), original).map_err(io_error)?;
    }
    let temp = sibling(path, TEMP_SUFFIX);
    fs::write(&temp, contents).map_err(io_error)?;
    fs::rename(&temp, path).map_err(|source| {
        let _ = fs::remove_file(&temp);
        io_error(source)
    })
}

/// `settings.json` → `settings.json.<suffix>`.
fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(suffix);
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command() -> HookCommand {
        HookCommand::new(
            Path::new("C:\\Program Files\\Monarch\\monarch.exe"),
            Path::new("C:\\Users\\me\\AppData\\Roaming\\com.monarch.desktop"),
        )
        .expect("command")
    }

    fn user_settings() -> Value {
        json!({
            "model": "opus",
            "permissions": { "allow": ["Bash(npm test)"] },
            "hooks": {
                "PreToolUse": [
                    { "matcher": "Bash", "hooks": [{ "type": "command", "command": "~/guard.sh" }] }
                ],
                "PreCompact": [
                    { "hooks": [{ "type": "command", "command": "echo compact" }] }
                ]
            },
            "statusLine": { "type": "command", "command": "status.sh" }
        })
    }

    #[test]
    fn install_adds_handlers_and_keeps_user_hooks() {
        let mut root = user_settings();
        apply_install(&mut root, &command()).expect("install");
        assert_eq!(inspect_value(&root, &command()), InstallState::Installed);

        let pre = root["hooks"]["PreToolUse"].as_array().expect("array");
        assert_eq!(pre.len(), 2);
        assert_eq!(pre[0], user_settings()["hooks"]["PreToolUse"][0]);
        assert_eq!(pre[1]["hooks"][0]["args"][0], HOOK_ARG);
        assert_eq!(pre[1]["hooks"][0]["async"], true);
        assert_eq!(
            root["hooks"]["PreCompact"],
            user_settings()["hooks"]["PreCompact"]
        );
        assert_eq!(
            root["hooks"]["SessionEnd"][0]["hooks"][0].get("async"),
            None
        );
        assert_eq!(root["model"], "opus");

        // Key order is preserved.
        let keys: Vec<&String> = root.as_object().expect("object").keys().collect();
        assert_eq!(keys, ["model", "permissions", "hooks", "statusLine"]);
    }

    #[test]
    fn install_is_idempotent_and_uninstall_restores_the_original() {
        let mut root = user_settings();
        apply_install(&mut root, &command()).expect("install");
        let once = root.clone();
        apply_install(&mut root, &command()).expect("install again");
        assert_eq!(root, once);

        assert!(apply_uninstall(&mut root));
        // Compared as text: `Value` equality ignores key order.
        assert_eq!(root.to_string(), user_settings().to_string());
        assert!(!apply_uninstall(&mut root));
        assert_eq!(inspect_value(&root, &command()), InstallState::NotInstalled);
    }

    #[test]
    fn uninstall_from_empty_settings_removes_the_hooks_section() {
        let mut root = json!({});
        apply_install(&mut root, &command()).expect("install");
        apply_uninstall(&mut root);
        assert_eq!(root, json!({}));
    }

    #[test]
    fn uninstall_keeps_user_handlers_sharing_a_group() {
        let mut root = json!({ "hooks": { "Stop": [ { "hooks": [
            { "type": "command", "command": "notify.sh" },
            command().handler(&HOOK_EVENTS[7])
        ] } ] } });
        assert!(apply_uninstall(&mut root));
        assert_eq!(
            root,
            json!({ "hooks": { "Stop": [ { "hooks": [
                { "type": "command", "command": "notify.sh" }
            ] } ] } })
        );
    }

    #[test]
    fn detects_outdated_or_partial_installs() {
        let mut root = json!({});
        apply_install(&mut root, &command()).expect("install");
        let moved = HookCommand::new(Path::new("D:\\Monarch\\monarch.exe"), Path::new("C:\\data"))
            .expect("command");
        assert_eq!(inspect_value(&root, &moved), InstallState::NeedsRepair);

        root["hooks"].as_object_mut().expect("hooks").remove("Stop");
        assert_eq!(inspect_value(&root, &command()), InstallState::NeedsRepair);

        apply_install(&mut root, &moved).expect("repair");
        assert_eq!(inspect_value(&root, &moved), InstallState::Installed);
    }

    #[test]
    fn refuses_unexpected_shapes_without_changes() {
        for mut root in [
            json!([]),
            json!({ "hooks": [] }),
            json!({ "hooks": { "Stop": { "not": "an array" } } }),
        ] {
            let before = root.clone();
            assert!(matches!(
                apply_install(&mut root, &command()),
                Err(InstallError::UnexpectedShape(_))
            ));
            assert_eq!(root, before);
        }
    }

    #[test]
    fn files_are_written_safely() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = settings_path(None, dir.path());
        assert_eq!(path, dir.path().join(".claude").join("settings.json"));

        // Missing file: created.
        assert!(install(&path, &command()).expect("install"));
        assert_eq!(
            inspect(&path, &command()).expect("inspect"),
            (InstallState::Installed, false)
        );
        assert!(!install(&path, &command()).expect("unchanged"));

        // Existing file: backed up, then rewritten.
        let original = serde_json::to_string_pretty(&user_settings()).expect("json");
        fs::write(&path, format!("\u{feff}{original}")).expect("write");
        assert!(install(&path, &command()).expect("install"));
        let backup = fs::read_to_string(sibling(&path, BACKUP_SUFFIX)).expect("backup");
        assert_eq!(backup, format!("\u{feff}{original}"));
        assert!(!sibling(&path, TEMP_SUFFIX).exists());

        assert!(uninstall(&path).expect("uninstall"));
        let (_, root) = read_settings(&path).expect("read").expect("exists");
        assert_eq!(root, user_settings());
        assert!(!uninstall(&path).expect("nothing to remove"));
    }

    #[test]
    fn invalid_json_is_never_overwritten() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("settings.json");
        fs::write(&path, "{ \"hooks\": ").expect("write");
        assert!(matches!(
            install(&path, &command()),
            Err(InstallError::InvalidJson { .. })
        ));
        assert!(matches!(
            uninstall(&path),
            Err(InstallError::InvalidJson { .. })
        ));
        assert_eq!(fs::read_to_string(&path).expect("read"), "{ \"hooks\": ");
    }

    #[test]
    fn reports_disable_all_hooks() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("settings.json");
        fs::write(&path, r#"{"disableAllHooks": true}"#).expect("write");
        assert_eq!(
            inspect(&path, &command()).expect("inspect"),
            (InstallState::NotInstalled, true)
        );
    }
}
