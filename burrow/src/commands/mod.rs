pub mod clean;
pub mod history;
pub mod installer;
pub mod optimize;
pub mod purge;

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use crate::history::OperationLog;
use crate::safety::{assert_deletable, is_protected};

/// Remove a file or directory, recording the operation.
pub fn remove_path(
    log: &OperationLog,
    command: &str,
    path: &Path,
    size: u64,
    dry_run: bool,
) -> Result<u64> {
    assert_deletable(path, None).map_err(|e| anyhow::anyhow!("{e}"))?;

    if dry_run {
        log.record(command, "dry-run-delete", path, size, true)?;
        return Ok(size);
    }

    if path.is_dir() {
        fs::remove_dir_all(path)
            .with_context(|| format!("remove directory {}", path.display()))?;
    } else if path.exists() {
        fs::remove_file(path)
            .with_context(|| format!("remove file {}", path.display()))?;
    }

    log.record(command, "delete", path, size, false)?;
    Ok(size)
}

/// Clear contents of a directory without removing the directory itself.
pub fn clear_directory(
    log: &OperationLog,
    command: &str,
    path: &Path,
    dry_run: bool,
) -> Result<u64> {
    if is_protected(path) {
        anyhow::bail!("refusing to clear protected path: {}", path.display());
    }
    if !path.is_dir() {
        return Ok(0);
    }

    let mut freed = 0u64;
    let entries: Vec<_> = fs::read_dir(path)
        .with_context(|| format!("read dir {}", path.display()))?
        .flatten()
        .map(|e| e.path())
        .collect();

    for entry in entries {
        if is_protected(&entry) {
            continue;
        }
        let size = crate::scan::dir_size(&entry);
        freed += remove_path(log, command, &entry, size, dry_run)?;
    }
    Ok(freed)
}
