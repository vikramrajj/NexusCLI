use std::path::{Component, Path, PathBuf};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum SafetyError {
    #[error("refusing to operate on protected path: {0}")]
    Protected(PathBuf),
    #[error("path escapes allowed boundary: {0}")]
    OutsideBoundary(PathBuf),
    #[error("path does not exist: {0}")]
    NotFound(PathBuf),
}

/// System paths that must never be deleted or modified by cleanup.
const PROTECTED_PREFIXES: &[&str] = &[
    "/",
    "/bin",
    "/boot",
    "/dev",
    "/etc",
    "/lib",
    "/lib64",
    "/opt",
    "/proc",
    "/root",
    "/run",
    "/sbin",
    "/srv",
    "/sys",
    "/usr",
    "/var/lib",
    "/var/run",
];

/// User paths that should never be touched during automated cleanup.
const PROTECTED_HOME_ENTRIES: &[&str] = &[
    ".ssh",
    ".gnupg",
    ".config",
    ".local/share/keyrings",
    ".password-store",
    ".pki",
];

/// Canonicalize a path if possible, otherwise return the original.
pub fn normalize(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// Returns true if `path` is under a protected system or sensitive user location.
pub fn is_protected(path: &Path) -> bool {
    let normalized = normalize(path);
    let path_str = normalized.to_string_lossy();

    for prefix in PROTECTED_PREFIXES {
        if path_str == *prefix {
            return true;
        }
        if *prefix != "/" && path_str.starts_with(&format!("{prefix}/")) {
            return true;
        }
    }

    if let Some(home) = home_dir() {
        let home = normalize(&home);
        if let Ok(rel) = normalized.strip_prefix(&home) {
            let rel_str = rel.to_string_lossy();
            for entry in PROTECTED_HOME_ENTRIES {
                if rel_str == *entry || rel_str.starts_with(&format!("{entry}/")) {
                    return true;
                }
            }
        }
    }

    false
}

/// Ensure `path` is safe to delete: exists, not protected, and within `boundary` if set.
pub fn assert_deletable(path: &Path, boundary: Option<&Path>) -> Result<(), SafetyError> {
    if !path.exists() {
        return Err(SafetyError::NotFound(path.to_path_buf()));
    }
    if is_protected(path) {
        return Err(SafetyError::Protected(path.to_path_buf()));
    }
    if let Some(boundary) = boundary {
        if !is_within(path, boundary) {
            return Err(SafetyError::OutsideBoundary(path.to_path_buf()));
        }
    }
    Ok(())
}

/// Check whether `path` is equal to or nested under `ancestor`.
pub fn is_within(path: &Path, ancestor: &Path) -> bool {
    let path = normalize(path);
    let ancestor = normalize(ancestor);
    path.starts_with(&ancestor)
}

/// Join path components safely without `..` traversal.
pub fn safe_join(base: &Path, parts: &[&str]) -> PathBuf {
    let mut result = base.to_path_buf();
    for part in parts {
        for component in Path::new(part).components() {
            match component {
                Component::Normal(c) => result.push(c),
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {}
            }
        }
    }
    result
}

pub fn home_dir() -> Option<PathBuf> {
    std::env::var("HOME").ok().map(PathBuf::from)
}

pub fn trash_dir() -> Option<PathBuf> {
    home_dir().map(|h| h.join(".local/share/Trash/files"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_system_paths() {
        assert!(is_protected(Path::new("/etc/passwd")));
        assert!(is_protected(Path::new("/usr/bin/bash")));
        assert!(!is_protected(Path::new("/tmp/burrow-test")));
    }

    #[test]
    fn protected_home_entries() {
        let home = home_dir().unwrap();
        assert!(is_protected(&home.join(".ssh/id_rsa")));
        assert!(is_protected(&home.join(".gnupg/pubring.kbx")));
    }
}
