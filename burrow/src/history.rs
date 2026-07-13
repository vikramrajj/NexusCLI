use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::config::config_dir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationEntry {
    pub timestamp: DateTime<Utc>,
    pub command: String,
    pub action: String,
    pub path: String,
    pub bytes: u64,
    pub dry_run: bool,
}

pub struct OperationLog {
    path: PathBuf,
    disabled: bool,
}

impl OperationLog {
    pub fn open() -> Result<Self> {
        let disabled = std::env::var("BURROW_NO_OPLOG")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let path = config_dir().join("operations.log");
        if !disabled {
            fs::create_dir_all(config_dir())?;
        }
        Ok(Self { path, disabled })
    }

    pub fn record(
        &self,
        command: &str,
        action: &str,
        path: &Path,
        bytes: u64,
        dry_run: bool,
    ) -> Result<()> {
        if self.disabled {
            return Ok(());
        }
        let entry = OperationEntry {
            timestamp: Utc::now(),
            command: command.to_string(),
            action: action.to_string(),
            path: path.display().to_string(),
            bytes,
            dry_run,
        };
        let line = serde_json::to_string(&entry)?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .with_context(|| format!("open log {}", self.path.display()))?;
        writeln!(file, "{line}")?;
        Ok(())
    }

    pub fn load_entries(&self) -> Result<Vec<OperationEntry>> {
        if !self.path.exists() {
            return Ok(Vec::new());
        }
        let data = fs::read_to_string(&self.path)?;
        let mut entries = Vec::new();
        for line in data.lines() {
            if line.trim().is_empty() {
                continue;
            }
            if let Ok(entry) = serde_json::from_str::<OperationEntry>(line) {
                entries.push(entry);
            }
        }
        entries.reverse();
        Ok(entries)
    }
}
