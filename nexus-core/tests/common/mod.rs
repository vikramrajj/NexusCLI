#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

/// Create a mock directory tree inside `root` with the given structure.
///
/// `tree` is a list of relative paths. Paths ending in `/` are directories,
/// otherwise they are files with their content set to the path name.
pub fn create_mock_tree(root: &Path, tree: &[&str]) {
    for entry in tree {
        let full = root.join(entry);
        if entry.ends_with('/') {
            fs::create_dir_all(&full).unwrap();
        } else {
            if let Some(parent) = full.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(&full, entry).unwrap();
        }
    }
}

/// Return the home directory path for history storage.
pub fn history_path() -> PathBuf {
    dirs_home().join(".nexus_history")
}

fn dirs_home() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}
