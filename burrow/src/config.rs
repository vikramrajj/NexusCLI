use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::safety::home_dir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BurrowConfig {
    #[serde(default)]
    pub clean_whitelist: Vec<String>,
    #[serde(default)]
    pub purge_paths: Vec<String>,
    #[serde(default = "default_purge_age_days")]
    pub purge_recent_days: u32,
}

fn default_purge_age_days() -> u32 {
    7
}

impl Default for BurrowConfig {
    fn default() -> Self {
        Self {
            clean_whitelist: Vec::new(),
            purge_paths: default_purge_paths(),
            purge_recent_days: default_purge_age_days(),
        }
    }
}

fn default_purge_paths() -> Vec<String> {
    let home = home_dir().unwrap_or_else(|| PathBuf::from("."));
    [
        home.join("Projects"),
        home.join("projects"),
        home.join("dev"),
        home.join("development"),
        home.join("GitHub"),
        home.join("git"),
        home.join("src"),
    ]
    .into_iter()
    .filter(|p| p.exists())
    .map(|p| p.to_string_lossy().into_owned())
    .collect()
}

pub fn config_dir() -> PathBuf {
    home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".config/burrow")
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

pub fn load_config() -> Result<BurrowConfig> {
    let path = config_path();
    if !path.exists() {
        return Ok(BurrowConfig::default());
    }
    let data = fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    Ok(serde_json::from_str(&data)?)
}

pub fn save_config(config: &BurrowConfig) -> Result<()> {
    let dir = config_dir();
    fs::create_dir_all(&dir)?;
    let data = serde_json::to_string_pretty(config)?;
    fs::write(config_path(), data)?;
    Ok(())
}

/// Returns true if `path` matches any whitelist glob pattern (simple prefix/substring match).
pub fn is_whitelisted(path: &Path, whitelist: &[String]) -> bool {
    let path_str = path.to_string_lossy();
    whitelist.iter().any(|pattern| {
        if pattern.contains('*') {
            let stripped = pattern.trim_matches('*');
            path_str.contains(stripped)
        } else {
            path_str.starts_with(pattern) || path_str.contains(pattern)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitelist_matching() {
        let patterns = vec!["*spotify*".to_string(), "/home/user/.cache/pip".to_string()];
        assert!(is_whitelisted(
            Path::new("/home/user/.cache/spotify/data"),
            &patterns
        ));
        assert!(is_whitelisted(
            Path::new("/home/user/.cache/pip/http"),
            &patterns
        ));
        assert!(!is_whitelisted(
            Path::new("/home/user/.cache/npm"),
            &patterns
        ));
    }
}
