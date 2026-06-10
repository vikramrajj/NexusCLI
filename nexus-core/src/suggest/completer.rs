use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::engine::gitignore::GitIgnoreFilter;

/// Fuzzy-matching path completer for file system entries.
///
/// Given a partial query string, returns matching file names from a seed
/// dictionary (for command completion) or from a file tree (for path
/// completion). Respects `.gitignore` filters and hidden-file conventions.
pub struct NexusCompleter {
    /// Known terms for history/command completion.
    terms: Vec<String>,
    /// Directory root for path completion.
    root: Option<PathBuf>,
    /// Parsed gitignore for path completion.
    gitignore: Option<GitIgnoreFilter>,
}

impl NexusCompleter {
    /// Build a completer seeded with command history terms.
    pub fn from_history(history: &[String]) -> Self {
        Self {
            terms: history.to_vec(),
            root: None,
            gitignore: None,
        }
    }

    /// Build a completer for path completion against the given directory.
    pub fn from_dir(root: &Path) -> Self {
        let gitignore = GitIgnoreFilter::load(root).ok().flatten();
        Self {
            terms: Vec::new(),
            root: Some(root.to_path_buf()),
            gitignore,
        }
    }

    /// Return suggestions that fuzzy-match the query from the term list.
    ///
    /// Uses case-insensitive prefix + substring matching. Terms that
    /// start with the query are ranked first, followed by substring matches.
    pub fn suggest(&self, query: &str) -> Vec<String> {
        if query.is_empty() {
            return self.terms.clone();
        }

        let query_lower = query.to_lowercase();
        let mut prefix_matches: Vec<String> = Vec::new();
        let mut substring_matches: Vec<String> = Vec::new();

        for term in &self.terms {
            let term_lower = term.to_lowercase();
            if term_lower.starts_with(&query_lower) {
                prefix_matches.push(term.clone());
            } else if term_lower.contains(&query_lower) {
                substring_matches.push(term.clone());
            }
        }

        prefix_matches.extend(substring_matches);
        prefix_matches
    }

    /// Return path completions matching the given partial input.
    ///
    /// Scans the root directory and returns visible file/directory names
    /// that match the query, excluding gitignored and hidden entries.
    pub fn complete_path(&self, query: &str) -> Vec<String> {
        let root = match &self.root {
            Some(r) => r,
            None => return Vec::new(),
        };

        let read_dir = match std::fs::read_dir(root) {
            Ok(rd) => rd,
            Err(_) => return Vec::new(),
        };

        let query_lower = query.to_lowercase();
        let mut results: Vec<String> = Vec::new();
        let mut seen = HashSet::new();

        for entry in read_dir.flatten() {
            let file_name = entry.file_name();
            let name_str = file_name.to_string_lossy().to_string();

            if seen.contains(&name_str) {
                continue;
            }

            let is_hidden = name_str.starts_with('.');

            let rel = Path::new(&name_str);
            if is_hidden
                || self
                    .gitignore
                    .as_ref()
                    .is_some_and(|gi| gi.is_ignored(rel))
            {
                continue;
            }

            let name_lower = name_str.to_lowercase();
            if name_lower.starts_with(&query_lower) || query_lower.is_empty() {
                seen.insert(name_str.clone());
                results.push(name_str);
            }
        }

        results.sort();
        results
    }
}
