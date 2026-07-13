use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use crate::scan::{dir_size, ScanItem};

#[derive(Debug, Clone)]
pub struct DirEntry {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub is_dir: bool,
    pub file_count: usize,
}

/// Scan immediate children of `root` and return sorted by size descending.
pub fn scan_directory(root: &Path, max_entries: usize) -> Vec<DirEntry> {
    let mut entries = Vec::new();
    if !root.is_dir() {
        return entries;
    }

    let Ok(read_dir) = std::fs::read_dir(root) else {
        return entries;
    };

    for entry in read_dir.flatten() {
        let path = entry.path();
        let name = entry
            .file_name()
            .to_string_lossy()
            .to_string();
        let (size, file_count, is_dir) = if path.is_dir() {
            (dir_size(&path), count_files(&path, 3), true)
        } else {
            let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
            (len, 1, false)
        };
        if size > 0 {
            entries.push(DirEntry {
                name,
                path,
                size,
                is_dir,
                file_count,
            });
        }
    }

    entries.sort_by_key(|b| std::cmp::Reverse(b.size));
    entries.truncate(max_entries);
    entries
}

/// Find large files under `root` above `min_bytes`.
pub fn find_large_files(root: &Path, min_bytes: u64, limit: usize) -> Vec<ScanItem> {
    let mut files = Vec::new();
    for entry in WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
    {
        let path = entry.path();
        if path.is_file() {
            if let Ok(meta) = entry.metadata() {
                let size = meta.len();
                if size >= min_bytes {
                    files.push(ScanItem::new(
                        path.file_name()
                            .unwrap_or_default()
                            .to_string_lossy(),
                        path.to_path_buf(),
                        size,
                        "large",
                    ));
                }
            }
        }
    }
    files.sort_by_key(|b| std::cmp::Reverse(b.size));
    files.truncate(limit);
    files
}

fn count_files(path: &Path, max_depth: usize) -> usize {
    let mut count = 0usize;
    for entry in WalkDir::new(path)
        .max_depth(max_depth)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
    {
        if entry.file_type().is_file() {
            count += 1;
        }
    }
    count
}
