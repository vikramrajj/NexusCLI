use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use crate::safety::home_dir;
use crate::scan::ScanItem;

const INSTALLER_EXTENSIONS: &[&str] = &[
    "deb", "rpm", "AppImage", "appimage", "tar.gz", "tar.xz", "tar.bz2", "zip", "run", "sh",
];

const INSTALLER_NAMES: &[&str] = &[
    "linux", "setup", "installer", "install", "amd64", "x86_64",
];

/// Scan common locations for leftover installer files.
pub fn scan_installers() -> Vec<ScanItem> {
    let mut items = Vec::new();
    let home = home_dir().unwrap_or_else(|| PathBuf::from("."));

    let search_roots = [
        home.join("Downloads"),
        home.join("Desktop"),
        home.join(".cache"),
        PathBuf::from("/var/cache/apt/archives"),
    ];

    for root in search_roots {
        if !root.exists() {
            continue;
        }
        for entry in WalkDir::new(&root)
            .max_depth(4)
            .follow_links(false)
            .into_iter()
            .filter_map(Result::ok)
        {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if !looks_like_installer(path) {
                continue;
            }
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if size == 0 {
                continue;
            }
            let source = classify_source(&root, &home);
            items.push(ScanItem::new(
                format!(
                    "{} ({})",
                    path.file_name().unwrap_or_default().to_string_lossy(),
                    source
                ),
                path.to_path_buf(),
                size,
                "installer",
            ));
        }
    }

    items.sort_by_key(|b| std::cmp::Reverse(b.size));
    items
}

fn looks_like_installer(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase();

    for ext in INSTALLER_EXTENSIONS {
        if name.ends_with(&format!(".{ext}")) || name.ends_with(ext) {
            return true;
        }
    }

    let size = path.metadata().map(|m| m.len()).unwrap_or(0);
    if size < 10 * 1024 * 1024 {
        return false;
    }

    INSTALLER_NAMES.iter().any(|kw| name.contains(kw))
}

fn classify_source(root: &Path, home: &Path) -> &'static str {
    let s = root.to_string_lossy();
    if s.contains("Downloads") {
        "Downloads"
    } else if s.contains("Desktop") {
        "Desktop"
    } else if s.contains("apt") {
        "APT cache"
    } else if s.starts_with(&home.to_string_lossy().to_string()) {
        "Home cache"
    } else {
        "Other"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;
    use tempfile::TempDir;

    #[test]
    fn detects_deb_installer() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("app_1.0_amd64.deb");
        let mut f = File::create(&path).unwrap();
        let data = "x".repeat(20 * 1024 * 1024);
        write!(f, "{data}").unwrap();
        assert!(looks_like_installer(&path));
    }
}
