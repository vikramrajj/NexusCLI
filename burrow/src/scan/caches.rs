use std::path::{Path, PathBuf};

use crate::config::is_whitelisted;
use crate::safety::{home_dir, is_protected, trash_dir};
use crate::scan::{dir_size, ScanItem};

/// Discover cleanable cache and temp locations on Linux.
pub fn scan_clean_targets(whitelist: &[String]) -> Vec<ScanItem> {
    let mut items = Vec::new();
    let home = home_dir();

    let candidates: Vec<(&str, PathBuf, &str)> = {
        let mut list = vec![
            ("User cache (~/.cache)", home_dir().map(|h| h.join(".cache")).unwrap_or_default(), "cache"),
            ("Temp files (/tmp)", PathBuf::from("/tmp"), "temp"),
            ("User temp (~/.local/share/Trash)", trash_dir().unwrap_or_default(), "trash"),
            ("Thumbnail cache", home_dir().map(|h| h.join(".cache/thumbnails")).unwrap_or_default(), "cache"),
            ("Font cache", home_dir().map(|h| h.join(".cache/fontconfig")).unwrap_or_default(), "cache"),
        ];

        if let Some(h) = &home {
            list.extend([
                ("Chrome cache", h.join(".cache/google-chrome"), "browser"),
                ("Chromium cache", h.join(".cache/chromium"), "browser"),
                ("Firefox cache", h.join(".cache/mozilla"), "browser"),
                ("Brave cache", h.join(".cache/BraveSoftware"), "browser"),
                ("npm cache", h.join(".npm"), "dev"),
                ("Yarn cache", h.join(".cache/yarn"), "dev"),
                ("pip cache", h.join(".cache/pip"), "dev"),
                ("Cargo registry cache", h.join(".cargo/registry"), "dev"),
                ("Go build cache", h.join(".cache/go-build"), "dev"),
                ("Gradle cache", h.join(".gradle/caches"), "dev"),
                ("Maven cache", h.join(".m2/repository"), "dev"),
                ("Snap cache", h.join(".cache/snap"), "package"),
                ("Flatpak cache", h.join(".cache/flatpak"), "package"),
            ].map(|(l, p, c)| (l, p, c)));
        }

        // System package caches (may need elevated permissions for some)
        list.extend([
            ("APT package cache", PathBuf::from("/var/cache/apt/archives"), "package"),
            ("DNF/YUM cache", PathBuf::from("/var/cache/dnf"), "package"),
            ("Pacman package cache", PathBuf::from("/var/cache/pacman/pkg"), "package"),
            ("Journal logs (vacuumable)", PathBuf::from("/var/log/journal"), "logs"),
        ].map(|(l, p, c)| (l, p, c)));

        list
    };

    for (label, path, category) in candidates {
        if path.as_os_str().is_empty() || !path.exists() {
            continue;
        }
        if is_protected(&path) || is_whitelisted(&path, whitelist) {
            continue;
        }
        let size = dir_size(&path);
        if size > 0 {
            items.push(ScanItem::new(label, path, size, category));
        }
    }

    items.sort_by_key(|b| std::cmp::Reverse(b.size));
    items
}

/// Scan for old log files in common locations.
pub fn scan_log_files(max_depth: usize) -> Vec<ScanItem> {
    let mut items = Vec::new();
    let candidates = [
        home_dir().map(|h| h.join(".local/share/logs")),
        home_dir().map(|h| h.join(".cache/logs")),
        Some(PathBuf::from("/var/log")),
    ];

    for base in candidates.into_iter().flatten() {
        if !base.exists() || is_protected(&base) {
            continue;
        }
        collect_logs(&base, max_depth, &mut items);
    }

    items.sort_by_key(|b| std::cmp::Reverse(b.size));
    items
}

fn collect_logs(path: &Path, depth: usize, items: &mut Vec<ScanItem>) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_logs(&p, depth.saturating_sub(1), items);
        } else if is_log_file(&p) {
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if size > 0 {
                let label = p.file_name().unwrap_or_default().to_string_lossy().to_string();
                items.push(ScanItem::new(label, p, size, "logs"));
            }
        }
    }
}

fn is_log_file(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name.ends_with(".log")
        || name.ends_with(".log.1")
        || name.ends_with(".old")
        || name.ends_with(".gz")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_returns_sorted_items() {
        let items = scan_clean_targets(&[]);
        for window in items.windows(2) {
            assert!(window[0].size >= window[1].size);
        }
    }
}
