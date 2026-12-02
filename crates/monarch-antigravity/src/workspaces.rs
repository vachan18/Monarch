//! Workspaces where Monarch installed workspace-level hooks.
//!
//! Antigravity has no list of the workspaces a user opens, so Monarch remembers the folders it
//! configured (`workspaces.json` in the connector directory). Diagnostics inspect each one, and
//! removing the integration removes Monarch's entry from every one of them.

use std::fs;
use std::path::{Component, Path, PathBuf};

use monarch_hook_runtime::config_file::{self, ConfigFileError};
use serde::{Deserialize, Serialize};

const REGISTRY_FILE: &str = "workspaces.json";
/// Most workspaces remembered; more is almost certainly a mistake.
pub const MAX_WORKSPACES: usize = 50;

#[derive(Debug, Default, Serialize, Deserialize)]
struct Registry {
    workspaces: Vec<PathBuf>,
}

#[derive(Debug, thiserror::Error)]
pub enum WorkspaceError {
    #[error("enter the full path of a workspace folder")]
    NotAbsolute,
    #[error("{} is not an existing folder", .0.display())]
    NotADirectory(PathBuf),
    #[error("Monarch can configure at most {MAX_WORKSPACES} workspaces")]
    TooMany,
    #[error(transparent)]
    File(#[from] ConfigFileError),
}

/// Validates a workspace folder entered by the user: an absolute path to an existing folder,
/// without `.` or `..` components and without a trailing separator.
///
/// # Errors
///
/// See [`WorkspaceError`].
pub fn validate(input: &str) -> Result<PathBuf, WorkspaceError> {
    let input = input.trim();
    let path = Path::new(input);
    if input.is_empty() || !path.is_absolute() || input.chars().any(char::is_control) {
        return Err(WorkspaceError::NotAbsolute);
    }
    if path
        .components()
        .any(|part| matches!(part, Component::CurDir | Component::ParentDir))
    {
        return Err(WorkspaceError::NotAbsolute);
    }
    // Rebuilding from components drops trailing and doubled separators.
    let path: PathBuf = path.components().collect();
    if !path.is_dir() {
        return Err(WorkspaceError::NotADirectory(path));
    }
    Ok(path)
}

/// The remembered workspaces, in the order they were added. A missing or unreadable registry
/// is empty.
#[must_use]
pub fn load(connector_dir: &Path) -> Vec<PathBuf> {
    fs::read(connector_dir.join(REGISTRY_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Registry>(&bytes).ok())
        .map(|registry| registry.workspaces)
        .unwrap_or_default()
}

/// Remembers `workspace`. Returns whether it was new.
///
/// # Errors
///
/// [`WorkspaceError::TooMany`] past [`MAX_WORKSPACES`], or a write error.
pub fn add(connector_dir: &Path, workspace: &Path) -> Result<bool, WorkspaceError> {
    let mut workspaces = load(connector_dir);
    if workspaces.iter().any(|known| same_path(known, workspace)) {
        return Ok(false);
    }
    if workspaces.len() >= MAX_WORKSPACES {
        return Err(WorkspaceError::TooMany);
    }
    workspaces.push(workspace.to_path_buf());
    save(connector_dir, workspaces)?;
    Ok(true)
}

/// Forgets `workspace`. Returns whether it was remembered.
///
/// # Errors
///
/// A write error.
pub fn remove(connector_dir: &Path, workspace: &Path) -> Result<bool, WorkspaceError> {
    let mut workspaces = load(connector_dir);
    let before = workspaces.len();
    workspaces.retain(|known| !same_path(known, workspace));
    if workspaces.len() == before {
        return Ok(false);
    }
    save(connector_dir, workspaces)?;
    Ok(true)
}

fn save(connector_dir: &Path, workspaces: Vec<PathBuf>) -> Result<(), WorkspaceError> {
    let value = serde_json::to_value(Registry { workspaces }).map_err(|source| {
        ConfigFileError::InvalidJson {
            path: connector_dir.join(REGISTRY_FILE),
            source,
        }
    })?;
    config_file::write_json(&connector_dir.join(REGISTRY_FILE), None, &value)?;
    Ok(())
}

/// Path equality ignoring letter case and separator style (Windows paths).
#[must_use]
pub fn same_path(a: &Path, b: &Path) -> bool {
    let normalize = |path: &Path| {
        path.to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_lowercase()
    };
    normalize(a) == normalize(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_workspace_paths() {
        let dir = tempfile::tempdir().expect("tempdir");
        let text = dir.path().to_str().expect("utf-8");
        assert_eq!(validate(&format!("  {text}  ")).expect("valid"), dir.path());
        assert!(matches!(
            validate("relative\\path"),
            Err(WorkspaceError::NotAbsolute)
        ));
        assert!(matches!(validate(""), Err(WorkspaceError::NotAbsolute)));
        assert!(matches!(
            validate(&format!("{text}/../x")),
            Err(WorkspaceError::NotAbsolute)
        ));
        let file = dir.path().join("file.txt");
        fs::write(&file, "x").expect("write");
        assert!(matches!(
            validate(file.to_str().expect("utf-8")),
            Err(WorkspaceError::NotADirectory(_))
        ));
        assert!(matches!(
            validate(dir.path().join("missing").to_str().expect("utf-8")),
            Err(WorkspaceError::NotADirectory(_))
        ));
    }

    #[test]
    fn remembers_workspaces_once() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(load(dir.path()).is_empty());
        assert!(add(dir.path(), Path::new("C:\\work\\api")).expect("add"));
        assert!(add(dir.path(), Path::new("C:\\work\\web")).expect("add"));
        assert!(!add(dir.path(), Path::new("c:/Work/API/")).expect("duplicate"));
        assert_eq!(
            load(dir.path()),
            [
                PathBuf::from("C:\\work\\api"),
                PathBuf::from("C:\\work\\web")
            ]
        );
        assert!(remove(dir.path(), Path::new("C:\\WORK\\api")).expect("remove"));
        assert!(!remove(dir.path(), Path::new("C:\\work\\api")).expect("gone"));
        assert_eq!(load(dir.path()), [PathBuf::from("C:\\work\\web")]);
    }

    #[test]
    fn caps_the_registry() {
        let dir = tempfile::tempdir().expect("tempdir");
        for index in 0..MAX_WORKSPACES {
            add(dir.path(), Path::new(&format!("C:\\w{index}"))).expect("add");
        }
        assert!(matches!(
            add(dir.path(), Path::new("C:\\one-more")),
            Err(WorkspaceError::TooMany)
        ));
    }
}
