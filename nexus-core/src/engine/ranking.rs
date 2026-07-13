use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::engine::walker::FileEntry;
use crate::error::NexusError;

/// A single entry in the frecency score store.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoreEntry {
    /// Relative path from project root.
    pub path: PathBuf,
    /// Number of times accessed.
    pub frequency: u64,
    /// Timestamp of last access.
    pub last_accessed: SystemTime,
    /// Computed frecency score.
    pub score: f64,
}

/// Manages frecency scoring for files.
///
/// Tracks how often and how recently files are accessed, computing
/// a composite score that surfaces the user's most-relevant files.
pub struct RankingEngine {
    scores: Vec<ScoreEntry>,
    max_entries: usize,
}

impl RankingEngine {
    /// Create a new ranking engine that retains at most `max_entries` entries.
    pub fn new(max_entries: usize) -> Self {
        Self {
            scores: Vec::new(),
            max_entries,
        }
    }

    /// Record an access to the given file path.
    ///
    /// Increments the file's frequency counter and updates its last-accessed
    /// timestamp. The score is recomputed immediately, and the internal list
    /// is re-sorted to maintain descending score order.
    pub fn record_access(&mut self, path: &Path) {
        let now = SystemTime::now();
        let path_buf = path.to_path_buf();

        if let Some(entry) = self.scores.iter_mut().find(|e| e.path == path_buf) {
            entry.frequency += 1;
            entry.last_accessed = now;
            entry.score = Self::compute_score(entry.frequency, entry.last_accessed, now);
        } else {
            let score = Self::compute_score(1, now, now);
            self.scores.push(ScoreEntry {
                path: path_buf,
                frequency: 1,
                last_accessed: now,
                score,
            });
        }

        // Re-sort after every mutation so hot_files always returns the
        // correct descending-score ordering. Ties broken by last_accessed
        // (most recent first, so truncation evicts the oldest entries).
        self.scores.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.last_accessed.cmp(&a.last_accessed))
        });

        // Truncate to max_entries, keeping the highest-scored entries.
        if self.scores.len() > self.max_entries {
            self.scores.truncate(self.max_entries);
        }
    }

    /// Compute the frecency score for a file.
    ///
    /// Score = frequency × 1/(1 + hours_since_last_access)
    /// This means a file accessed frequently and recently gets the highest score.
    pub fn compute_score(frequency: u64, last_accessed: SystemTime, now: SystemTime) -> f64 {
        if frequency == 0 {
            return 0.0;
        }
        let duration = now.duration_since(last_accessed).unwrap_or_default();
        let hours = duration.as_secs_f64() / 3600.0;
        frequency as f64 * (1.0 / (1.0 + hours))
    }

    /// Return the top N hot files by frecency score.
    pub fn hot_files(&self, n: usize) -> Vec<&ScoreEntry> {
        self.scores.iter().take(n).collect()
    }

    /// Return the score for a given file path, or None if never accessed.
    pub fn get_score(&self, path: &Path) -> Option<f64> {
        self.scores
            .iter()
            .find(|e| e.path == path)
            .map(|e| e.score)
    }

    /// Sort file entries by frecency score (descending).
    /// Entries with no recorded score are placed at the end.
    pub fn sort_by_rank(&self, entries: &mut [FileEntry]) {
        entries.sort_by(|a, b| {
            let score_a = self.get_score(&a.relative_path).unwrap_or(0.0);
            let score_b = self.get_score(&b.relative_path).unwrap_or(0.0);
            score_b
                .partial_cmp(&score_a)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }

    /// Persist scores to disk as JSON.
    ///
    /// Writes to a temporary file then renames for atomicity.
    pub fn save(&self, path: &Path) -> Result<(), NexusError> {
        let json = serde_json::to_string_pretty(&self.scores)
            .map_err(|e| NexusError::History(format!("serialize scores: {}", e)))?;

        let temp_path = path.with_extension("tmp");
        std::fs::write(&temp_path, &json)
            .map_err(|e| NexusError::History(format!("write scores: {}", e)))?;
        std::fs::rename(&temp_path, path)
            .map_err(|e| NexusError::History(format!("rename scores: {}", e)))?;

        Ok(())
    }

    /// Load scores from a JSON file on disk.
    ///
    /// Returns an empty engine if the file does not exist.
    pub fn load(path: &Path) -> Result<Self, NexusError> {
        let contents = match std::fs::read_to_string(path) {
            Ok(c) => c,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::new(100));
            }
            Err(e) => return Err(NexusError::History(format!("read scores: {}", e))),
        };

        let scores: Vec<ScoreEntry> = serde_json::from_str(&contents)
            .map_err(|e| NexusError::History(format!("parse scores: {}", e)))?;

        let max_entries = scores.len().max(10);
        Ok(Self {
            scores,
            max_entries,
        })
    }
}
