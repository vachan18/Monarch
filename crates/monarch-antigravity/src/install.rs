//! Adds and removes Monarch's hooks in Antigravity `hooks.json` files.
//!
//! Antigravity reads hooks from the global `~/.gemini/config/hooks.json` and from
//! `<workspace>/.agents/hooks.json` (workspace hooks load once the folder is trusted). The file
//! maps hook names to configurations; each configuration lists handlers per event:
//!
//! ```json
//! {
//!   "monarch": {
//!     "SessionStart": [{ "type": "command", "command": "…", "timeout": 10 }],
//!     "PreToolUse": [{ "matcher": "*", "hooks": [{ "type": "command", "command": "…", "timeout": 10 }] }]
//!   }
//! }
//! ```
//!
//! Rules:
//!
//! - **Only Monarch's own entry is touched.** Monarch adds one named entry, [`ENTRY_NAME`].
//!   Entries whose every handler runs [`crate::HOOK_ARG`] are Monarch's; all other entries keep
//!   their content and order. If the user already has an unrelated entry with that name,
//!   installation stops instead of replacing it.
//! - **Safe writes** (`monarch-hook-runtime::config_file`): invalid JSON is never rewritten,
//!   the previous file is backed up and the new one is renamed into place.
//! - **No leftovers.** Removing Monarch's entry from a file that then holds nothing deletes the
//!   file, and an emptied workspace `.agents` folder.
//! - **Quoted for the shell that runs it.** Antigravity passes the `command` string to
//!   `cmd.exe` on Windows (per its release notes) and to a POSIX shell elsewhere. Paths are
//!   quoted only when needed; paths the shell would reinterpret even inside quotes are refused.
//! - **Cannot decide anything.** The hook answers with neutral responses (see
//!   [`crate::hook::response`]).

use std::fs;
use std::path::{Path, PathBuf};

use monarch_hook_runtime::config_file::{self, ConfigFileError};
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::{DATA_DIR_ARG, HOOK_ARG};

/// Name of Monarch's entry in `hooks.json` (shown in Antigravity's hook list).
pub const ENTRY_NAME: &str = "monarch";
/// Every documented hook event, in lifecycle order. See [`crate::mapping`].
pub const HOOK_EVENTS: [&str; 6] = [
    "SessionStart",
    "PreInvocation",
    "PreToolUse",
    "PostToolUse",
    "PostInvocation",
    "Stop",
];
/// Events whose handlers are grouped under a tool-name `matcher`.
const TOOL_EVENTS: [&str; 2] = ["PreToolUse", "PostToolUse"];
/// Matches every tool.
const MATCH_ALL_TOOLS: &str = "*";
/// Seconds before Antigravity cancels the hook. The hook normally finishes in milliseconds;
/// this bounds a hung delivery well below Antigravity's 30-second default.
pub const HOOK_TIMEOUT_SECS: u64 = 10;
/// Folder holding workspace-level agent configuration.
pub const WORKSPACE_CONFIG_DIR: &str = ".agents";
const HOOKS_FILE: &str = "hooks.json";

/// Whether Monarch's hooks are present in one `hooks.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallState {
    /// No Monarch entry is present.
    NotInstalled,
    /// Exactly the expected entry is present.
    Installed,
    /// A Monarch entry is present but outdated (for example the executable moved), renamed or
    /// duplicated. Installing again repairs it.
    NeedsRepair,
}

/// The installation state of one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Inspection {
    pub state: InstallState,
    /// Monarch's entry is present but turned off in Antigravity (`"enabled": false`).
    pub disabled: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    #[error(transparent)]
    File(#[from] ConfigFileError),
    #[error("{} is not a JSON object; it was not changed", .0.display())]
    UnexpectedShape(PathBuf),
    #[error(
        "{} already has a hook named `{ENTRY_NAME}` that Monarch did not create; rename it, then try again",
        .0.display()
    )]
    NameTaken(PathBuf),
    #[error("this path cannot be used in a hook command: {}", .0.display())]
    UnsupportedPath(PathBuf),
}

/// The shell Antigravity runs hook commands with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    /// `cmd.exe` (Windows).
    Cmd,
    /// A POSIX shell (macOS, Linux).
    Posix,
}

impl Shell {
    /// The shell of this platform.
    #[must_use]
    pub const fn current() -> Self {
        if cfg!(windows) {
            Self::Cmd
        } else {
            Self::Posix
        }
    }

    /// `arg` as one shell word, or `None` if it cannot be passed safely.
    #[must_use]
    pub fn quote(self, arg: &str) -> Option<String> {
        if arg.is_empty() || arg.chars().any(char::is_control) {
            return None;
        }
        let plain = arg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '\\' | '/' | ':' | '.' | '_' | '-'));
        match self {
            // Inside double quotes cmd.exe still expands `%VAR%` (and `!VAR!` when delayed
            // expansion is on), and a `"` cannot be escaped.
            Self::Cmd if arg.contains(['"', '%', '!']) => None,
            Self::Cmd if plain => Some(arg.to_owned()),
            Self::Cmd => Some(format!("\"{arg}\"")),
            Self::Posix if plain && !arg.contains('\\') => Some(arg.to_owned()),
            Self::Posix => Some(format!("'{}'", arg.replace('\'', r"'\''"))),
        }
    }
}

/// The command Antigravity runs for Monarch's hooks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookCommand {
    command: String,
}

impl HookCommand {
    /// `exe` is the Monarch executable; `data_dir` its data directory (holding the service
    /// file). Quoted for the platform's shell.
    ///
    /// # Errors
    ///
    /// [`InstallError::UnsupportedPath`] if a path is not Unicode or cannot be quoted safely.
    pub fn new(exe: &Path, data_dir: &Path) -> Result<Self, InstallError> {
        Self::for_shell(exe, data_dir, Shell::current())
    }

    /// As [`HookCommand::new`], for a given shell.
    ///
    /// # Errors
    ///
    /// See [`HookCommand::new`].
    pub fn for_shell(exe: &Path, data_dir: &Path, shell: Shell) -> Result<Self, InstallError> {
        let quote = |path: &Path| {
            path.to_str()
                .and_then(|text| shell.quote(text))
                .ok_or_else(|| InstallError::UnsupportedPath(path.to_path_buf()))
        };
        Ok(Self {
            command: format!(
                "{} {HOOK_ARG} {DATA_DIR_ARG} {}",
                quote(exe)?,
                quote(data_dir)?
            ),
        })
    }

    /// The command line.
    #[must_use]
    pub fn command_line(&self) -> &str {
        &self.command
    }

    /// Monarch's configuration entry: one handler for every event.
    #[must_use]
    pub fn entry(&self) -> Value {
        let handler = json!({
            "type": "command",
            "command": self.command,
            "timeout": HOOK_TIMEOUT_SECS,
        });
        let mut entry = Map::new();
        for event in HOOK_EVENTS {
            let item = if TOOL_EVENTS.contains(&event) {
                json!({ "matcher": MATCH_ALL_TOOLS, "hooks": [handler.clone()] })
            } else {
                handler.clone()
            };
            entry.insert(event.to_owned(), Value::Array(vec![item]));
        }
        Value::Object(entry)
    }
}

/// The global hooks file: `~/.gemini/config/hooks.json`.
#[must_use]
pub fn global_hooks_path(home_dir: &Path) -> PathBuf {
    home_dir.join(".gemini").join("config").join(HOOKS_FILE)
}

/// A workspace's hooks file: `<workspace>/.agents/hooks.json`.
#[must_use]
pub fn workspace_hooks_path(workspace: &Path) -> PathBuf {
    workspace.join(WORKSPACE_CONFIG_DIR).join(HOOKS_FILE)
}

/// The `command` strings of every handler in one configuration entry.
fn handler_commands(entry: &Value) -> Vec<Option<&str>> {
    let Some(events) = entry.as_object() else {
        return Vec::new();
    };
    events
        .values()
        .filter_map(Value::as_array)
        .flatten()
        .flat_map(|item| match item.get("hooks").and_then(Value::as_array) {
            Some(handlers) => handlers.iter().collect::<Vec<_>>(),
            None => vec![item],
        })
        .map(|handler| handler.get("command").and_then(Value::as_str))
        .collect()
}

/// Whether `entry` is Monarch's: it has handlers and every one runs the Monarch hook.
#[must_use]
pub fn is_monarch_entry(entry: &Value) -> bool {
    let commands = handler_commands(entry);
    !commands.is_empty()
        && commands.iter().all(|command| {
            command.is_some_and(|command| command.split_whitespace().any(|word| word == HOOK_ARG))
        })
}

/// Names of Monarch's entries in `root`.
fn monarch_entries(root: &Value) -> Vec<String> {
    root.as_object()
        .map(|entries| {
            entries
                .iter()
                .filter(|(_, entry)| is_monarch_entry(entry))
                .map(|(name, _)| name.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// Installation state of a parsed `hooks.json`.
#[must_use]
pub fn inspect_value(root: &Value, command: &HookCommand) -> Inspection {
    let ours = monarch_entries(root);
    let disabled = ours
        .iter()
        .any(|name| root[name.as_str()].get("enabled") == Some(&Value::Bool(false)));
    let state = match ours.as_slice() {
        [] => InstallState::NotInstalled,
        [name] if name == ENTRY_NAME => {
            let mut entry = root[ENTRY_NAME].clone();
            if let Some(entry) = entry.as_object_mut() {
                entry.shift_remove("enabled");
            }
            if entry == command.entry() {
                InstallState::Installed
            } else {
                InstallState::NeedsRepair
            }
        }
        _ => InstallState::NeedsRepair,
    };
    Inspection { state, disabled }
}

/// Removes Monarch's entries. Returns whether anything changed.
pub fn apply_uninstall(root: &mut Value) -> bool {
    let ours = monarch_entries(root);
    let Some(entries) = root.as_object_mut() else {
        return false;
    };
    for name in &ours {
        // `shift_remove` keeps the order of the remaining entries.
        entries.shift_remove(name);
    }
    !ours.is_empty()
}

/// Installs (or repairs) Monarch's entry in a parsed `hooks.json`. Re-enables it if it was
/// turned off, since installing is an explicit request to monitor.
///
/// # Errors
///
/// [`InstallError::UnexpectedShape`] if `root` is not an object, [`InstallError::NameTaken`]
/// if another entry is called [`ENTRY_NAME`]. `root` is unchanged on error.
pub fn apply_install(
    root: &mut Value,
    command: &HookCommand,
    path: &Path,
) -> Result<(), InstallError> {
    let entries = root
        .as_object()
        .ok_or_else(|| InstallError::UnexpectedShape(path.to_path_buf()))?;
    if entries
        .get(ENTRY_NAME)
        .is_some_and(|entry| !is_monarch_entry(entry))
    {
        return Err(InstallError::NameTaken(path.to_path_buf()));
    }
    apply_uninstall(root);
    if let Some(entries) = root.as_object_mut() {
        entries.insert(ENTRY_NAME.to_owned(), command.entry());
    }
    Ok(())
}

/// Installation state of the file at `path` (missing counts as not installed).
///
/// # Errors
///
/// See [`ConfigFileError`].
pub fn inspect(path: &Path, command: &HookCommand) -> Result<Inspection, InstallError> {
    Ok(match config_file::read_json(path)? {
        None => Inspection {
            state: InstallState::NotInstalled,
            disabled: false,
        },
        Some((_, root)) => inspect_value(&root, command),
    })
}

/// Installs or repairs Monarch's hooks in the file at `path`, creating it if needed. Returns
/// whether the file changed.
///
/// # Errors
///
/// See [`InstallError`]. The file is unchanged on error.
pub fn install(path: &Path, command: &HookCommand) -> Result<bool, InstallError> {
    let (original, mut root) = match config_file::read_json(path)? {
        Some((bytes, root)) => (Some(bytes), root),
        None => (None, Value::Object(Map::new())),
    };
    let before = root.clone();
    apply_install(&mut root, command, path)?;
    // `Value` equality ignores key order; repairing also moves Monarch's entry to the end, which
    // is a change worth writing.
    let same_order = match (root.as_object(), before.as_object()) {
        (Some(after), Some(before)) => after.keys().eq(before.keys()),
        _ => false,
    };
    if original.is_some() && root == before && same_order {
        return Ok(false);
    }
    config_file::write_json(path, original.as_deref(), &root)?;
    Ok(true)
}

/// Removes Monarch's hooks from the file at `path`. A file left empty is deleted, and so is an
/// emptied workspace `.agents` folder. Returns whether anything changed.
///
/// # Errors
///
/// See [`InstallError`]. The file is unchanged on error.
pub fn uninstall(path: &Path) -> Result<bool, InstallError> {
    let Some((original, mut root)) = config_file::read_json(path)? else {
        return Ok(false);
    };
    if !apply_uninstall(&mut root) {
        return Ok(false);
    }
    let io_error = |source| {
        InstallError::File(ConfigFileError::Io {
            path: path.to_path_buf(),
            source,
        })
    };
    if root.as_object().is_some_and(Map::is_empty) {
        fs::remove_file(path).map_err(io_error)?;
        if let Some(dir) = path.parent()
            && dir
                .file_name()
                .is_some_and(|name| name == WORKSPACE_CONFIG_DIR)
        {
            // Fails, harmlessly, when the folder holds anything else.
            let _ = fs::remove_dir(dir);
        }
        return Ok(true);
    }
    config_file::write_json(path, Some(&original), &root)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use monarch_hook_runtime::config_file::{BACKUP_SUFFIX, TEMP_SUFFIX, sibling};

    use super::*;

    fn command() -> HookCommand {
        HookCommand::for_shell(
            Path::new("C:\\Program Files\\Monarch\\monarch.exe"),
            Path::new("C:\\Users\\me\\AppData\\Roaming\\com.monarch.desktop"),
            Shell::Cmd,
        )
        .expect("command")
    }

    /// Modeled on the hooks.json of an official Antigravity plugin, plus a disabled entry.
    fn user_hooks() -> Value {
        json!({
            "dak-setup-sync": {
                "SessionStart": [
                    { "type": "command", "command": "node skills/dak-setup/scripts/dak-setup.js sync" }
                ]
            },
            "safety-gate": {
                "enabled": false,
                "PreToolUse": [
                    { "matcher": "run_command", "hooks": [
                        { "type": "command", "command": "./scripts/guard.sh", "timeout": 5 }
                    ] }
                ]
            }
        })
    }

    #[test]
    fn quotes_for_cmd_only_when_needed() {
        assert_eq!(
            command().command_line(),
            "\"C:\\Program Files\\Monarch\\monarch.exe\" --monarch-antigravity-hook --data-dir C:\\Users\\me\\AppData\\Roaming\\com.monarch.desktop"
        );
        let plain = HookCommand::for_shell(
            Path::new("C:\\Users\\me\\AppData\\Local\\Monarch\\monarch.exe"),
            Path::new("C:\\Users\\me\\AppData\\Roaming\\com.monarch.desktop"),
            Shell::Cmd,
        )
        .expect("command");
        assert!(!plain.command_line().contains('"'));
        assert_eq!(
            Shell::Cmd.quote("C:\\a (x86)\\b&c"),
            Some("\"C:\\a (x86)\\b&c\"".to_owned())
        );
        for unsafe_path in [
            "C:\\100%\\m.exe",
            "C:\\a\"b",
            "C:\\wow!\\m.exe",
            "C:\\a\nb",
            "",
        ] {
            assert_eq!(Shell::Cmd.quote(unsafe_path), None, "{unsafe_path:?}");
        }
        assert!(matches!(
            HookCommand::for_shell(Path::new("C:\\100%\\m.exe"), Path::new("C:\\d"), Shell::Cmd),
            Err(InstallError::UnsupportedPath(_))
        ));
    }

    #[test]
    fn quotes_for_posix_shells() {
        assert_eq!(
            Shell::Posix.quote("/opt/monarch/monarch").as_deref(),
            Some("/opt/monarch/monarch")
        );
        assert_eq!(
            Shell::Posix
                .quote("/Users/O'Neil/My Apps/monarch")
                .as_deref(),
            Some("'/Users/O'\\''Neil/My Apps/monarch'")
        );
        assert_eq!(
            Shell::Posix.quote("/a/$HOME").as_deref(),
            Some("'/a/$HOME'")
        );
    }

    #[test]
    fn entry_registers_every_documented_event() {
        let entry = command().entry();
        let events: Vec<&String> = entry.as_object().expect("object").keys().collect();
        assert_eq!(events, HOOK_EVENTS);
        assert_eq!(entry["PreToolUse"][0]["matcher"], "*");
        assert_eq!(
            entry["PreToolUse"][0]["hooks"][0]["command"],
            command().command_line()
        );
        assert_eq!(entry["Stop"][0]["type"], "command");
        assert_eq!(entry["Stop"][0]["timeout"], HOOK_TIMEOUT_SECS);
        assert!(entry["Stop"][0].get("matcher").is_none());
        assert!(is_monarch_entry(&entry));
    }

    #[test]
    fn install_adds_one_entry_and_keeps_user_hooks() {
        let mut root = user_hooks();
        apply_install(&mut root, &command(), Path::new("hooks.json")).expect("install");
        let names: Vec<&String> = root.as_object().expect("object").keys().collect();
        assert_eq!(names, ["dak-setup-sync", "safety-gate", ENTRY_NAME]);
        assert_eq!(root["safety-gate"], user_hooks()["safety-gate"]);
        assert_eq!(
            inspect_value(&root, &command()),
            Inspection {
                state: InstallState::Installed,
                disabled: false
            }
        );
    }

    #[test]
    fn install_is_idempotent_and_uninstall_restores_the_original() {
        let mut root = user_hooks();
        apply_install(&mut root, &command(), Path::new("hooks.json")).expect("install");
        let once = root.to_string();
        apply_install(&mut root, &command(), Path::new("hooks.json")).expect("again");
        assert_eq!(root.to_string(), once);
        assert!(apply_uninstall(&mut root));
        assert_eq!(root.to_string(), user_hooks().to_string());
        assert!(!apply_uninstall(&mut root));
    }

    #[test]
    fn never_replaces_a_foreign_entry_with_the_same_name() {
        let mut root =
            json!({ ENTRY_NAME: { "Stop": [{ "type": "command", "command": "say done" }] } });
        let before = root.clone();
        assert!(matches!(
            apply_install(&mut root, &command(), Path::new("hooks.json")),
            Err(InstallError::NameTaken(_))
        ));
        assert_eq!(root, before);
        assert!(!apply_uninstall(&mut root));
        // An entry mixing user and Monarch handlers is the user's.
        let mut mixed = json!({ "mine": { "Stop": [
            { "type": "command", "command": "say done" },
            { "type": "command", "command": command().command_line() }
        ] } });
        assert!(!apply_uninstall(&mut mixed));
        assert!(matches!(
            apply_install(&mut json!([]), &command(), Path::new("hooks.json")),
            Err(InstallError::UnexpectedShape(_))
        ));
    }

    #[test]
    fn detects_outdated_renamed_and_disabled_entries() {
        let mut root = json!({});
        apply_install(&mut root, &command(), Path::new("hooks.json")).expect("install");
        let moved = HookCommand::for_shell(
            Path::new("D:\\Monarch\\monarch.exe"),
            Path::new("C:\\data"),
            Shell::Cmd,
        )
        .expect("command");
        assert_eq!(
            inspect_value(&root, &moved).state,
            InstallState::NeedsRepair
        );

        root[ENTRY_NAME]["enabled"] = Value::Bool(false);
        assert_eq!(
            inspect_value(&root, &command()),
            Inspection {
                state: InstallState::Installed,
                disabled: true
            }
        );
        // Repair re-enables.
        apply_install(&mut root, &command(), Path::new("hooks.json")).expect("repair");
        assert!(!inspect_value(&root, &command()).disabled);

        // Renamed by the user: still Monarch's, but needs repair (and repair renames it back).
        let entry = root
            .as_object_mut()
            .expect("object")
            .shift_remove(ENTRY_NAME)
            .expect("entry");
        root["my-monarch"] = entry;
        assert_eq!(
            inspect_value(&root, &command()).state,
            InstallState::NeedsRepair
        );
        apply_install(&mut root, &command(), Path::new("hooks.json")).expect("repair");
        assert_eq!(root.as_object().expect("object").len(), 1);
        assert_eq!(
            inspect_value(&root, &command()).state,
            InstallState::Installed
        );
    }

    #[test]
    fn global_file_is_created_backed_up_and_cleaned_up() {
        let home = tempfile::tempdir().expect("tempdir");
        let path = global_hooks_path(home.path());
        assert_eq!(
            path,
            home.path()
                .join(".gemini")
                .join("config")
                .join("hooks.json")
        );

        assert!(install(&path, &command()).expect("create"));
        assert!(!install(&path, &command()).expect("unchanged"));
        assert_eq!(
            inspect(&path, &command()).expect("inspect").state,
            InstallState::Installed
        );
        // Monarch's file held only Monarch's entry: removing deletes it, not the folder.
        assert!(uninstall(&path).expect("uninstall"));
        assert!(!path.exists());
        assert!(path.parent().expect("parent").exists());
        assert!(!uninstall(&path).expect("nothing to remove"));

        // A user's file: backed up, then restored exactly on removal.
        let original = serde_json::to_string_pretty(&user_hooks()).expect("json");
        fs::write(&path, format!("\u{feff}{original}")).expect("write");
        assert!(install(&path, &command()).expect("install"));
        assert_eq!(
            fs::read_to_string(sibling(&path, BACKUP_SUFFIX)).expect("backup"),
            format!("\u{feff}{original}")
        );
        assert!(!sibling(&path, TEMP_SUFFIX).exists());
        assert!(uninstall(&path).expect("uninstall"));
        let (_, root) = config_file::read_json(&path)
            .expect("read")
            .expect("exists");
        assert_eq!(root.to_string(), user_hooks().to_string());
    }

    #[test]
    fn workspace_folder_is_removed_only_when_monarch_created_everything() {
        let workspace = tempfile::tempdir().expect("tempdir");
        let path = workspace_hooks_path(workspace.path());
        install(&path, &command()).expect("install");
        uninstall(&path).expect("uninstall");
        assert!(!workspace.path().join(WORKSPACE_CONFIG_DIR).exists());

        // Other files in `.agents` keep the folder.
        install(&path, &command()).expect("install");
        let rules = workspace.path().join(WORKSPACE_CONFIG_DIR).join("rules.md");
        fs::write(&rules, "# rules").expect("write");
        uninstall(&path).expect("uninstall");
        assert!(rules.exists());
        assert!(!path.exists());
    }

    #[test]
    fn invalid_json_is_never_overwritten() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("hooks.json");
        fs::write(&path, "{ \"a\": ").expect("write");
        assert!(matches!(
            install(&path, &command()),
            Err(InstallError::File(ConfigFileError::InvalidJson { .. }))
        ));
        assert!(matches!(
            uninstall(&path),
            Err(InstallError::File(ConfigFileError::InvalidJson { .. }))
        ));
        assert_eq!(fs::read_to_string(&path).expect("read"), "{ \"a\": ");
    }
}
