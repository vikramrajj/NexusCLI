//! Shared path helpers for Nexus data directories.

use std::path::{Path, PathBuf};

/// User-level Nexus home: `~/.nexus`.
pub fn nexus_home() -> PathBuf {
    let home = std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    home.join(".nexus")
}

/// Per-project code graph database path: `<root>/.nexus/codegraph.db`.
///
/// Falls back to `~/.nexus/codegraph.db` when `root` is not usable.
pub fn codegraph_db_path(project_root: &Path) -> PathBuf {
    let local = project_root.join(".nexus").join("codegraph.db");
    if let Some(parent) = local.parent() {
        let _ = std::fs::create_dir_all(parent);
        return local;
    }
    let home = nexus_home();
    let _ = std::fs::create_dir_all(&home);
    home.join("codegraph.db")
}

/// Global scores file: `~/.nexus/scores.json`.
pub fn scores_path() -> PathBuf {
    let home = nexus_home();
    let _ = std::fs::create_dir_all(&home);
    home.join("scores.json")
}

/// Global history file: `~/.nexus/history.json`.
pub fn history_path() -> PathBuf {
    let home = nexus_home();
    let _ = std::fs::create_dir_all(&home);
    home.join("history.json")
}

/// Global memory store directory: `~/.nexus/memory/`.
pub fn memory_dir() -> PathBuf {
    let dir = nexus_home().join("memory");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Per-project memory path: `<root>/.nexus/memory/entries.json`.
pub fn project_memory_path(project_root: &Path) -> PathBuf {
    let dir = project_root.join(".nexus").join("memory");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("entries.json")
}

/// Open path for memory: project-local when `project_root` is Some, else global.
pub fn memory_store_path(project_root: Option<&Path>) -> PathBuf {
    match project_root {
        Some(root) => project_memory_path(root),
        None => memory_dir().join("entries.json"),
    }
}
