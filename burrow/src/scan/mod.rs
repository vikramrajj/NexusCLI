pub mod caches;
pub mod disk;
pub mod installers;
pub mod projects;

use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct ScanItem {
    pub label: String,
    pub path: PathBuf,
    pub size: u64,
    pub category: String,
}

impl ScanItem {
    pub fn new(label: impl Into<String>, path: PathBuf, size: u64, category: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            path,
            size,
            category: category.into(),
        }
    }
}

/// Recursively compute total size of a directory (symlinks not followed).
pub fn dir_size(path: &std::path::Path) -> u64 {
    if !path.exists() {
        return 0;
    }
    if path.is_file() {
        return path.metadata().map(|m| m.len()).unwrap_or(0);
    }
    let mut total = 0u64;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                total = total.saturating_add(dir_size(&p));
            } else {
                total = total.saturating_add(entry.metadata().map(|m| m.len()).unwrap_or(0));
            }
        }
    }
    total
}
