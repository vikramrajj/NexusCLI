use std::path::Path;

use tokio::fs::File;
use tokio::io::{AsyncBufReadExt, BufReader};

/// State for the right-pane preview widget.
#[derive(Default)]
pub struct PreviewState {
    /// Whether the preview pane is currently active (Space toggled).
    pub is_active: bool,
    /// First N lines of the selected file.
    pub preview_lines: Vec<String>,
    /// Human-readable size string.
    pub human_size: String,
    /// Permission string (e.g., "-rw-r--r--").
    pub permissions: String,
    /// Total line count.
    pub total_lines: usize,
    /// Whether the file is binary.
    pub is_binary: bool,
    /// Whether the entry is a directory.
    pub is_dir: bool,
    /// Currently previewed file path.
    pub file_path: String,
}

impl PreviewState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Load the first 10 lines of the given file for quick-look preview.
    ///
    /// Handles directories and binary files gracefully.
    pub async fn load_preview(&mut self, path: &Path, is_dir: bool) {
        self.is_active = true;
        self.file_path = path.display().to_string();
        self.is_dir = is_dir;
        self.preview_lines.clear();

        if is_dir {
            self.is_binary = false;
            match tokio::fs::read_dir(path).await {
                Ok(mut rd) => {
                    let mut count = 0;
                    while rd.next_entry().await.ok().flatten().is_some() {
                        count += 1;
                    }
                    self.preview_lines.push(format!("{} entries", count));
                }
                Err(e) => {
                    self.preview_lines.push(format!("Error: {}", e));
                }
            }
            return;
        }

        self.permissions = match std::fs::metadata(path) {
            Ok(meta) => {
                self.human_size = human_bytes(meta.len());
                permissions_string(&meta)
            }
            Err(_) => {
                self.human_size = "?".to_string();
                "???".to_string()
            }
        };

        let file = match File::open(path).await {
            Ok(f) => f,
            Err(e) => {
                self.preview_lines.push(format!("Cannot open: {}", e));
                return;
            }
        };

        let mut reader = BufReader::new(file);
        let mut line = String::new();
        let mut preview_count = 0;
        let mut total_count = 0;

        loop {
            line.clear();
            match reader.read_line(&mut line).await {
                Ok(0) => break,
                Ok(_) => {
                    total_count += 1;
                    if total_count == 1 && line.contains('\0') {
                        self.is_binary = true;
                        self.preview_lines.clear();
                        self.preview_lines.push("[Binary file]".to_string());
                        self.total_lines = 0;
                        return;
                    }
                    if preview_count < 10 {
                        let trimmed = line.trim_end_matches('\n').trim_end_matches('\r');
                        self.preview_lines.push(truncate(trimmed, 200));
                        preview_count += 1;
                    }
                }
                Err(e) => {
                    self.preview_lines.push(format!("Read error: {}", e));
                    break;
                }
            }
        }

        self.total_lines = total_count;
    }
}

/// Convert a byte count to a human-readable string.
fn human_bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB"];
    let mut size = bytes as f64;
    let mut unit_idx = 0;
    while size >= 1024.0 && unit_idx < UNITS.len() - 1 {
        size /= 1024.0;
        unit_idx += 1;
    }
    format!("{:.1} {}", size, UNITS[unit_idx])
}

/// Build a Unix-like permission string from file metadata.
#[cfg(unix)]
fn permissions_string(meta: &std::fs::Metadata) -> String {
    use std::os::unix::fs::PermissionsExt;
    let mode = meta.permissions().mode();
    let mut s = String::with_capacity(10);
    s.push(if meta.is_dir() { 'd' } else { '-' });
    s.push(if mode & 0o400 != 0 { 'r' } else { '-' });
    s.push(if mode & 0o200 != 0 { 'w' } else { '-' });
    s.push(if mode & 0o100 != 0 { 'x' } else { '-' });
    s.push(if mode & 0o040 != 0 { 'r' } else { '-' });
    s.push(if mode & 0o020 != 0 { 'w' } else { '-' });
    s.push(if mode & 0o010 != 0 { 'x' } else { '-' });
    s.push(if mode & 0o004 != 0 { 'r' } else { '-' });
    s.push(if mode & 0o002 != 0 { 'w' } else { '-' });
    s.push(if mode & 0o001 != 0 { 'x' } else { '-' });
    s
}

#[cfg(not(unix))]
fn permissions_string(_meta: &std::fs::Metadata) -> String {
    "---------".to_string()
}

/// Truncate a string to `max_len` characters, appending "…" if truncated.
fn truncate(s: &str, max_len: usize) -> String {
    if s.chars().count() <= max_len {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_len - 1).collect();
        out.push('…');
        out
    }
}
