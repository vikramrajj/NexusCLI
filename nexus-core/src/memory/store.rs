//! Persistent memory store backed by a single JSON file.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::NexusError;
use crate::paths::memory_dir;

/// Category of a memory entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemoryKind {
    Fact,
    Decision,
    Gotcha,
    Pattern,
    Note,
}

impl MemoryKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "fact" => Some(Self::Fact),
            "decision" => Some(Self::Decision),
            "gotcha" => Some(Self::Gotcha),
            "pattern" => Some(Self::Pattern),
            "note" => Some(Self::Note),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Fact => "fact",
            Self::Decision => "decision",
            Self::Gotcha => "gotcha",
            Self::Pattern => "pattern",
            Self::Note => "note",
        }
    }
}

/// A single cross-session memory entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub id: String,
    pub kind: MemoryKind,
    pub content: String,
    pub tags: Vec<String>,
    /// Unix timestamp (seconds).
    pub created_at: u64,
}

/// JSON-backed store for memory entries.
pub struct MemoryStore {
    path: PathBuf,
    entries: Vec<MemoryEntry>,
    next_seq: u64,
}

impl MemoryStore {
    /// Open (or create) the default store at `~/.nexus/memory/entries.json`.
    pub fn open_default() -> Result<Self, NexusError> {
        Self::open(&memory_dir().join("entries.json"))
    }

    /// Open project-scoped memory at `<root>/.nexus/memory/entries.json`.
    pub fn open_project(project_root: &Path) -> Result<Self, NexusError> {
        Self::open(&crate::paths::project_memory_path(project_root))
    }

    /// Open a store at an explicit path (used by tests).
    pub fn open(path: &Path) -> Result<Self, NexusError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                NexusError::History(format!("create memory dir: {}", e))
            })?;
        }

        let entries: Vec<MemoryEntry> = if path.exists() {
            let raw = fs::read_to_string(path)
                .map_err(|e| NexusError::History(format!("read memory: {}", e)))?;
            if raw.trim().is_empty() {
                Vec::new()
            } else {
                serde_json::from_str(&raw).map_err(|e| {
                    NexusError::History(format!("parse memory JSON: {}", e))
                })?
            }
        } else {
            Vec::new()
        };

        let next_seq = entries.len() as u64 + 1;

        Ok(Self {
            path: path.to_path_buf(),
            entries,
            next_seq,
        })
    }

    /// All entries in insertion order (newest last).
    pub fn list(&self) -> &[MemoryEntry] {
        &self.entries
    }

    /// Add a new memory entry and persist.
    pub fn add(
        &mut self,
        kind: MemoryKind,
        content: impl Into<String>,
        tags: Vec<String>,
    ) -> Result<MemoryEntry, NexusError> {
        let content = content.into();
        let id = format!("m{}-{}", now_secs(), self.next_seq);
        self.next_seq += 1;
        let created_at = now_secs();
        let entry = MemoryEntry {
            id: id.clone(),
            kind,
            content,
            tags,
            created_at,
        };
        self.entries.push(entry.clone());
        self.save()?;
        Ok(entry)
    }

    /// Remove an entry by id. Returns true if something was removed.
    pub fn forget(&mut self, id: &str) -> Result<bool, NexusError> {
        let before = self.entries.len();
        self.entries.retain(|e| e.id != id);
        let removed = self.entries.len() != before;
        if removed {
            self.save()?;
        }
        Ok(removed)
    }

    /// Look up by exact id.
    pub fn get(&self, id: &str) -> Option<&MemoryEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    fn save(&self) -> Result<(), NexusError> {
        let json = serde_json::to_string_pretty(&self.entries)
            .map_err(|e| NexusError::History(format!("serialize memory: {}", e)))?;
        let temp = self.path.with_extension("tmp");
        {
            let mut file = fs::File::create(&temp).map_err(|e| {
                NexusError::History(format!("create memory temp: {}", e))
            })?;
            file.write_all(json.as_bytes()).map_err(|e| {
                NexusError::History(format!("write memory: {}", e))
            })?;
            file.flush()
                .map_err(|e| NexusError::History(format!("flush memory: {}", e)))?;
        }
        fs::rename(&temp, &self.path)
            .map_err(|e| NexusError::History(format!("rename memory: {}", e)))?;
        Ok(())
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}


