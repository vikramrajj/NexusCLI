//! Memory Lens: cross-session facts, decisions, gotchas, and patterns.

pub mod search;
pub mod store;

pub use search::search_entries;
pub use store::{MemoryEntry, MemoryKind, MemoryStore};
