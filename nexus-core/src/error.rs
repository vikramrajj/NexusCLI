use std::path::PathBuf;
use thiserror::Error;

/// Central error type for all Nexus operations.
/// Uses `thiserror` for ergonomic `From` impls and display formatting.
#[derive(Error, Debug)]
pub enum NexusError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Permission denied: {path}")]
    PermissionDenied { path: PathBuf },

    #[error("File index overflow")]
    IndexOverflow,

    #[error("History load/save failed: {0}")]
    History(String),

    #[error("TUI terminal error: {0}")]
    Terminal(String),

    #[error("Walk error: {0}")]
    Walk(String),
}
