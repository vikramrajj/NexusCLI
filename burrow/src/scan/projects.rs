use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use walkdir::WalkDir;

use crate::scan::dir_size;

/// Known build artifact directory names and their labels.
const ARTIFACT_DIRS: &[(&str, &str)] = &[
    ("node_modules", "node_modules"),
    ("target", "target (Rust)"),
    ("dist", "dist"),
    ("build", "build"),
    (".next", ".next (Next.js)"),
    (".nuxt", ".nuxt"),
    ("venv", "venv (Python)"),
    (".venv", ".venv (Python)"),
    ("__pycache__", "__pycache__"),
    (".pytest_cache", ".pytest_cache"),
    ("vendor", "vendor (PHP/Go)"),
    (".gradle", ".gradle"),
    ("cmake-build-debug", "cmake-build-debug"),
    ("cmake-build-release", "cmake-build-release"),
    (".turbo", ".turbo"),
    (".parcel-cache", ".parcel-cache"),
];

/// Scan configured paths for build artifacts.
pub fn scan_project_artifacts(
    search_paths: &[String],
    recent_days: u32,
) -> Vec<ProjectArtifact> {
    let mut artifacts = Vec::new();
    let recent_cutoff = SystemTime::now() - Duration::from_secs(u64::from(recent_days) * 86_400);

    for root_str in search_paths {
        let root = PathBuf::from(root_str);
        if !root.is_dir() {
            continue;
        }
        for entry in WalkDir::new(&root)
            .max_depth(6)
            .follow_links(false)
            .into_iter()
            .filter_map(Result::ok)
        {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let dir_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let Some((_, label)) = ARTIFACT_DIRS.iter().find(|(name, _)| *name == dir_name) else {
                continue;
            };

            let size = dir_size(path);
            if size == 0 {
                continue;
            }

            let project_name = find_project_name(path);
            let modified = std::fs::metadata(path)
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            let is_recent = modified > recent_cutoff;

            artifacts.push(ProjectArtifact {
                project: project_name,
                artifact_type: (*label).to_string(),
                path: path.to_path_buf(),
                size,
                is_recent,
            });
        }
    }

    artifacts.sort_by_key(|b| std::cmp::Reverse(b.size));
    artifacts
}

#[derive(Debug, Clone)]
pub struct ProjectArtifact {
    pub project: String,
    pub artifact_type: String,
    pub path: PathBuf,
    pub size: u64,
    pub is_recent: bool,
}

fn find_project_name(artifact_path: &Path) -> String {
    let mut current = artifact_path.parent();
    while let Some(dir) = current {
        if let Some(name) = dir.file_name() {
            let name = name.to_string_lossy();
            if name != "node_modules"
                && name != "target"
                && name != "build"
                && name != "dist"
                && !name.starts_with('.')
            {
                return name.to_string();
            }
        }
        current = dir.parent();
    }
    artifact_path
        .parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "unknown".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn finds_node_modules() {
        let tmp = TempDir::new().unwrap();
        let project = tmp.path().join("my-app");
        let nm = project.join("node_modules");
        fs::create_dir_all(&nm).unwrap();
        fs::write(nm.join("pkg.js"), "x".repeat(1000)).unwrap();

        let found = scan_project_artifacts(&[tmp.path().to_string_lossy().to_string()], 7);
        assert!(!found.is_empty());
        assert_eq!(found[0].artifact_type, "node_modules");
    }
}
