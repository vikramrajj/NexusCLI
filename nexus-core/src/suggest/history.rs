use std::collections::VecDeque;
use std::fs;
use std::io::Write;
use std::path::PathBuf;

use crate::error::NexusError;

/// Maximum entries persisted to disk.
const DEFAULT_MAX_ENTRIES: usize = 100;

/// Persistent command history backed by a JSON file on disk.
///
/// Stores commands in `~/.nexus_history` (or a custom path) as a JSON
/// array. Writes are atomic (temp-file + rename) to prevent corruption.
pub struct PersistentHistory {
    path: PathBuf,
    entries: VecDeque<String>,
    max_entries: usize,
    dirty: bool,
}

impl PersistentHistory {
    /// Create an empty history that saves to the given path.
    pub fn with_path(path: PathBuf) -> Self {
        Self {
            path,
            entries: VecDeque::new(),
            max_entries: DEFAULT_MAX_ENTRIES,
            dirty: false,
        }
    }

    /// Load history from the given file path.
    ///
    /// Returns an empty history if the file does not exist or cannot be parsed.
    pub fn load(path: PathBuf) -> Result<Self, NexusError> {
        let contents = match fs::read_to_string(&path) {
            Ok(c) => c,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self {
                    path,
                    entries: VecDeque::new(),
                    max_entries: DEFAULT_MAX_ENTRIES,
                    dirty: false,
                });
            }
            Err(e) => return Err(NexusError::History(e.to_string())),
        };

        let entries: Vec<String> = serde_json::from_str(&contents)
            .map_err(|e| NexusError::History(format!("JSON parse error: {}", e)))?;

        let mut deque = VecDeque::new();
        for entry in entries {
            deque.push_back(entry);
        }

        Ok(Self {
            path,
            entries: deque,
            max_entries: DEFAULT_MAX_ENTRIES,
            dirty: false,
        })
    }

    /// Add a new entry to the history.
    ///
    /// Deduplicates consecutive identical entries and truncates to
    /// `max_entries` (oldest evicted first).
    pub fn add(&mut self, entry: String) {
        if self.entries.back() != Some(&entry) {
            self.entries.push_back(entry);
            while self.entries.len() > self.max_entries {
                self.entries.pop_front();
            }
            self.dirty = true;
        }
    }

    /// Persist history to disk atomically.
    ///
    /// Writes to a temporary file then renames it over the target path
    /// to avoid corruption from partial writes.
    pub fn save(&self) -> Result<(), NexusError> {
        let entries: Vec<&String> = self.entries.iter().collect();
        let json = serde_json::to_string_pretty(&entries)
            .map_err(|e| NexusError::History(format!("JSON serialize error: {}", e)))?;

        // Atomic write: temp file + rename
        let temp_path = self.path.with_extension("tmp");
        {
            let mut file = fs::File::create(&temp_path).map_err(|e| {
                NexusError::History(format!("cannot create temp file: {}", e))
            })?;
            file.write_all(json.as_bytes()).map_err(|e| {
                NexusError::History(format!("cannot write history: {}", e))
            })?;
            file.flush()
                .map_err(|e| NexusError::History(format!("flush error: {}", e)))?;
        }
        fs::rename(&temp_path, &self.path)
            .map_err(|e| NexusError::History(format!("rename error: {}", e)))?;

        Ok(())
    }

    /// Return a reference to the stored entries.
    pub fn entries(&self) -> &VecDeque<String> {
        &self.entries
    }

    /// Return whether there are unsaved changes.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }
}
