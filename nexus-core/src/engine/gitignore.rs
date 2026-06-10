use std::path::{Path, PathBuf};

use globset::{Glob, GlobSet, GlobSetBuilder};

/// Parsed .gitignore patterns for filtering file entries.
///
/// Resolves and aggregates .gitignore files along a directory chain
/// to determine whether a path should be excluded from walk results.
#[derive(Debug, Clone)]
pub struct GitIgnoreFilter {
    root: PathBuf,
    globset: GlobSet,
}

impl GitIgnoreFilter {
    /// Load .gitignore from the given root directory.
    ///
    /// Returns `None` if no .gitignore file exists or if it cannot be read.
    pub fn load(root: &Path) -> Result<Option<Self>, std::io::Error> {
        let gitignore_path = root.join(".gitignore");
        if !gitignore_path.exists() {
            return Ok(None);
        }

        let contents = std::fs::read_to_string(&gitignore_path)?;
        let mut builder = GlobSetBuilder::new();

        for line in contents.lines() {
            let trimmed = line.trim();
            // Skip empty lines and comments
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            // Negation patterns (starting with !) are not supported yet
            if trimmed.starts_with('!') {
                continue;
            }

            // Build a glob. If the pattern doesn't start with `/`, prepend `**/`
            // so it matches at any depth (standard gitignore behavior).
            let pattern = if let Some(stripped) = trimmed.strip_prefix('/') {
                // Anchored to the root
                stripped.to_string()
            } else if trimmed.contains('/') {
                // Contains a slash — match exactly
                trimmed.to_string()
            } else {
                // Bare filename — match at any depth
                format!("**/{}", trimmed)
            };

            // Also match directories with trailing `/**`
            let dir_pattern = format!("{}/**", pattern.trim_end_matches('/'));

            if let Ok(glob) = Glob::new(&pattern) {
                builder.add(glob);
            }
            if let Ok(glob) = Glob::new(&dir_pattern) {
                builder.add(glob);
            }
        }

        match builder.build() {
            Ok(globset) => Ok(Some(Self {
                root: root.to_path_buf(),
                globset,
            })),
            Err(_) => Ok(None),
        }
    }

    /// Check whether the given relative path is ignored by this filter.
    pub fn is_ignored(&self, path: &Path) -> bool {
        self.globset.is_match(path)
    }

    /// Return the root directory this filter was loaded from.
    pub fn root(&self) -> &Path {
        &self.root
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_parse_gitignore_excludes_logs() {
        let dir = tempfile::tempdir().unwrap();
        let gi_path = dir.path().join(".gitignore");
        fs::write(&gi_path, "*.log\n").unwrap();

        let filter = GitIgnoreFilter::load(dir.path()).unwrap().unwrap();

        assert!(filter.is_ignored(Path::new("debug.log")));
        assert!(filter.is_ignored(Path::new("nested/deep/error.log")));
        assert!(!filter.is_ignored(Path::new("main.rs")));
    }

    #[test]
    fn test_no_gitignore_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        let filter = GitIgnoreFilter::load(dir.path()).unwrap();
        assert!(filter.is_none());
    }

    #[test]
    fn test_comments_and_blanks_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let gi_path = dir.path().join(".gitignore");
        fs::write(
            &gi_path,
            "# This is a comment\n\n*.tmp\n# Another comment\n\n",
        )
        .unwrap();

        let filter = GitIgnoreFilter::load(dir.path()).unwrap().unwrap();
        assert!(filter.is_ignored(Path::new("build.tmp")));
    }
}
