use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::error::NexusError;
use crate::engine::gitignore::GitIgnoreFilter;
use crate::engine::ranking::RankingEngine;

/// Metadata extracted from a file or directory entry.
#[derive(Debug, Clone)]
pub struct FileMetadata {
    /// Unix permission bits (e.g., 0o644). 0 on non-Unix.
    pub mode: u32,
    /// Size in bytes.
    pub size: u64,
    /// Last modification time.
    pub modified: SystemTime,
    /// Whether this entry is a directory.
    pub is_dir: bool,
    /// Whether this entry is a symlink.
    pub is_symlink: bool,
}

#[cfg(unix)]
fn file_mode(meta: &std::fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode()
}

#[cfg(not(unix))]
fn file_mode(_meta: &std::fs::Metadata) -> u32 {
    0
}

/// A discovered file system entry with its metadata and depth from root.
#[derive(Debug, Clone)]
pub struct FileEntry {
    /// Relative path from the walk root.
    pub relative_path: PathBuf,
    /// Absolute path on disk.
    pub absolute_path: PathBuf,
    /// File metadata.
    pub metadata: FileMetadata,
    /// Directory depth from root (0 = root itself).
    pub depth: usize,
}

/// Configuration for a recursive file system walk.
#[derive(Debug, Clone)]
pub struct WalkConfig {
    /// Maximum directory depth to traverse. 0 means unlimited.
    pub max_depth: usize,
    /// Whether to follow symbolic links.
    pub follow_symlinks: bool,
    /// Whether to include hidden entries (names starting with '.').
    pub include_hidden: bool,
    /// Whether to respect .gitignore files.
    pub respect_gitignore: bool,
}

impl Default for WalkConfig {
    fn default() -> Self {
        Self {
            max_depth: 0,
            follow_symlinks: false,
            include_hidden: false,
            respect_gitignore: true,
        }
    }
}

/// Core file system walker.
///
/// Performs recursive directory traversal using `tokio::fs`, collecting
/// file entries with metadata. Respects .gitignore patterns, depth limits,
/// and hidden-file filtering.
pub struct FileWalker {
    root: PathBuf,
    config: WalkConfig,
    gitignore_filter: Option<GitIgnoreFilter>,
}

impl FileWalker {
    /// Create a new walker rooted at the given path with default configuration.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let gitignore_filter = if root.join(".gitignore").exists() {
            GitIgnoreFilter::load(&root).ok().flatten()
        } else {
            None
        };

        Self {
            root,
            config: WalkConfig::default(),
            gitignore_filter,
        }
    }

    /// Override the walk configuration.
    pub fn with_config(mut self, config: WalkConfig) -> Self {
        self.config = config;
        self
    }

    /// Explicitly set the gitignore filter.
    pub fn with_gitignore(mut self, filter: Option<GitIgnoreFilter>) -> Self {
        self.gitignore_filter = filter;
        self
    }

    /// Return a reference to the root path.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Return a reference to the current config.
    pub fn config(&self) -> &WalkConfig {
        &self.config
    }

    /// Check whether a relative path should be ignored based on gitignore
    /// rules and hidden-file settings. The `.git` directory is always skipped.
    pub fn is_ignored(&self, relative_path: &Path, is_hidden: bool) -> bool {
        // Always skip .git directories
        if relative_path.starts_with(".git") {
            return true;
        }
        if is_hidden && !self.config.include_hidden {
            return true;
        }
        if let Some(ref filter) = self.gitignore_filter {
            if filter.is_ignored(relative_path) {
                return true;
            }
        }
        false
    }

    /// Recursively walk the file tree starting from root.
    ///
    /// Returns all discovered entries sorted by depth, then alphabetically.
    /// Uses `tokio::spawn` for subdirectory recursion to keep large trees
    /// responsive.
    pub async fn walk(&self) -> Result<Vec<FileEntry>, NexusError> {
        let mut entries = Vec::new();
        self.walk_dir(&self.root, 0, &mut entries).await?;
        // Sort by depth, then by path name
        entries.sort_by(|a, b| {
            a.depth
                .cmp(&b.depth)
                .then_with(|| a.relative_path.cmp(&b.relative_path))
        });
        Ok(entries)
    }

    /// Search for entries whose filename fuzzy-matches the given query.
    ///
    /// Walks the tree and filters entries using a case-insensitive substring
    /// match on the file name.
    pub async fn search(&self, query: &str) -> Result<Vec<FileEntry>, NexusError> {
        self.search_internal(query, None).await
    }

    /// Search with frecency ranking.
    ///
    /// Same as `search`, but sorts results by frecency score (descending)
    /// when a `RankingEngine` is provided. Entries with no recorded score
    /// sort after all scored entries.
    pub async fn search_ranked(
        &self,
        query: &str,
        ranking: Option<&RankingEngine>,
    ) -> Result<Vec<FileEntry>, NexusError> {
        self.search_internal(query, ranking).await
    }

    /// Internal search that optionally ranks results by frecency.
    async fn search_internal(
        &self,
        query: &str,
        ranking: Option<&RankingEngine>,
    ) -> Result<Vec<FileEntry>, NexusError> {
        let all = self.walk().await?;
        let query_lower = query.to_lowercase();
        let mut results: Vec<FileEntry> = all
            .into_iter()
            .filter(|entry| {
                entry
                    .relative_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.to_lowercase().contains(&query_lower))
                    .unwrap_or(false)
            })
            .collect();

        if let Some(ranking) = ranking {
            ranking.sort_by_rank(&mut results);
        } else {
            // Default sort: depth then path (same as walk)
            results.sort_by(|a, b| {
                a.depth
                    .cmp(&b.depth)
                    .then_with(|| a.relative_path.cmp(&b.relative_path))
            });
        }

        Ok(results)
    }

    /// Search using a gitignore-style glob pattern.
    ///
    /// Uses the `globset` crate to match file paths against the given pattern.
    /// Results can optionally be frecency-ranked.
    pub async fn search_glob(
        &self,
        pattern: &str,
        ranking: Option<&RankingEngine>,
    ) -> Result<Vec<FileEntry>, NexusError> {
        use globset::{Glob, GlobSetBuilder};

        let all = self.walk().await?;

        let mut builder = GlobSetBuilder::new();
        let glob_pattern = if pattern.contains('/') {
            pattern.to_string()
        } else {
            format!("**/{}", pattern)
        };
        builder.add(
            Glob::new(&glob_pattern)
                .map_err(|e| NexusError::History(format!("invalid glob: {}", e)))?,
        );
        let globset = builder
            .build()
            .map_err(|e| NexusError::History(format!("glob build: {}", e)))?;

        let mut results: Vec<FileEntry> = all
            .into_iter()
            .filter(|entry| globset.is_match(&entry.relative_path))
            .collect();

        if let Some(ranking) = ranking {
            ranking.sort_by_rank(&mut results);
        } else {
            results.sort_by(|a, b| {
                a.depth
                    .cmp(&b.depth)
                    .then_with(|| a.relative_path.cmp(&b.relative_path))
            });
        }

        Ok(results)
    }

    /// Inspect a single file and return its metadata without walking.
    pub async fn inspect(&self, path: &Path) -> Result<FileMetadata, NexusError> {
        let absolute = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.root.join(path)
        };

        let meta = tokio::fs::symlink_metadata(&absolute).await?;

        let mode = file_mode(&meta);
        let is_dir = meta.is_dir();
        let is_symlink = meta.file_type().is_symlink();

        Ok(FileMetadata {
            mode,
            size: meta.len(),
            modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            is_dir,
            is_symlink,
        })
    }

    /// Internal recursive directory walker.
    /// Boxed to allow recursion in async context.
    fn walk_dir<'a>(
        &'a self,
        dir: &'a Path,
        depth: usize,
        entries: &'a mut Vec<FileEntry>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), NexusError>> + Send + 'a>> {
        Box::pin(async move {
        if self.config.max_depth > 0 && depth >= self.config.max_depth {
            return Ok(());
        }

        let mut read_dir = match tokio::fs::read_dir(dir).await {
            Ok(rd) => rd,
            Err(e) => {
                if e.kind() == std::io::ErrorKind::PermissionDenied {
                    return Err(NexusError::PermissionDenied {
                        path: dir.to_path_buf(),
                    });
                }
                return Err(NexusError::Io(e));
            }
        };

        let mut child_dirs: VecDeque<PathBuf> = VecDeque::new();

        while let Some(entry) = read_dir.next_entry().await? {
            let abs_path = entry.path();
            let file_name = abs_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            let is_hidden = file_name.starts_with('.');

            let rel_path = abs_path
                .strip_prefix(&self.root)
                .unwrap_or(&abs_path)
                .to_path_buf();

            if self.is_ignored(&rel_path, is_hidden) {
                continue;
            }

            let symlink_meta = tokio::fs::symlink_metadata(&abs_path).await?;

            let metadata = FileMetadata {
                mode: file_mode(&symlink_meta),
                size: symlink_meta.len(),
                modified: symlink_meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                is_dir: symlink_meta.is_dir(),
                is_symlink: symlink_meta.file_type().is_symlink(),
            };

            if metadata.is_dir {
                child_dirs.push_back(abs_path.clone());
            }

            entries.push(FileEntry {
                relative_path: rel_path,
                absolute_path: abs_path,
                metadata,
                depth,
            });
        }

        // Recurse into subdirectories sequentially.
        // Background indexing (tokio::spawn) is done at the TUI level by
        // spawning the entire walk as a single background task.
        for child_dir in child_dirs {
            self.walk_dir(&child_dir, depth + 1, entries).await?;
        }

        Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::ranking::RankingEngine;
    use std::fs;

    fn create_mock_tree(root: &Path, tree: &[&str]) {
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

    #[tokio::test]
    async fn test_search_basic_substring() {
        let dir = tempfile::tempdir().unwrap();
        create_mock_tree(dir.path(), &[
            "src/main.rs",
            "src/lib.rs",
            "README.md",
            "Cargo.toml",
        ]);
        let walker = FileWalker::new(dir.path());
        let results = walker.search("main").await.unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].relative_path, PathBuf::from("src/main.rs"));
    }

    #[tokio::test]
    async fn test_search_case_insensitive() {
        let dir = tempfile::tempdir().unwrap();
        create_mock_tree(dir.path(), &[
            "Src/Main.rs",
            "src/lib.rs",
        ]);
        let walker = FileWalker::new(dir.path());
        let results = walker.search("main").await.unwrap();
        assert_eq!(results.len(), 1);
    }

    #[tokio::test]
    async fn test_search_ranked_with_frecency() {
        let dir = tempfile::tempdir().unwrap();
        create_mock_tree(dir.path(), &[
            "src/core.rs",
            "src/utils.rs",
            "README.md",
        ]);

        let mut ranking = RankingEngine::new(100);
        // Access utils.rs more than core.rs
        ranking.record_access(Path::new("src/utils.rs"));
        ranking.record_access(Path::new("src/utils.rs"));
        ranking.record_access(Path::new("src/utils.rs"));
        ranking.record_access(Path::new("src/core.rs"));

        let walker = FileWalker::new(dir.path());
        let results = walker.search_ranked("rs", Some(&ranking)).await.unwrap();

        assert_eq!(results.len(), 2);
        // utils.rs should be first (higher frecency)
        assert_eq!(results[0].relative_path, PathBuf::from("src/utils.rs"));
        assert_eq!(results[1].relative_path, PathBuf::from("src/core.rs"));
    }

    #[tokio::test]
    async fn test_search_ranked_with_no_score() {
        let dir = tempfile::tempdir().unwrap();
        create_mock_tree(dir.path(), &[
            "src/a.rs",
            "src/b.rs",
        ]);

        let ranking = RankingEngine::new(100);
        let walker = FileWalker::new(dir.path());
        // No scores recorded — order should be default (depth, path)
        let results = walker.search_ranked("rs", Some(&ranking)).await.unwrap();
        assert_eq!(results.len(), 2);
    }

    #[tokio::test]
    async fn test_search_glob_pattern() {
        let dir = tempfile::tempdir().unwrap();
        create_mock_tree(dir.path(), &[
            "src/main.rs",
            "src/foo.rs",
            "tests/bar.rs",
            "docs/readme.md",
            "Cargo.toml",
        ]);
        let walker = FileWalker::new(dir.path());
        // Match all .rs files
        let results = walker.search_glob("*.rs", None).await.unwrap();
        assert_eq!(results.len(), 3);
        // All should be .rs files
        for entry in &results {
            assert!(entry.relative_path.to_string_lossy().ends_with(".rs"));
        }
    }
}
