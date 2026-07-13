//! Lightweight substring/tag search over memory entries.

use super::store::{MemoryEntry, MemoryKind};

/// Search entries by free-text query and optional kind filter.
///
/// Matches if the query appears (case-insensitive) in content or any tag.
/// Empty query returns all entries (optionally filtered by kind).
pub fn search_entries<'a>(
    entries: &'a [MemoryEntry],
    query: &str,
    kind: Option<&MemoryKind>,
) -> Vec<&'a MemoryEntry> {
    let q = query.trim().to_lowercase();
    entries
        .iter()
        .filter(|e| kind.map(|k| &e.kind == k).unwrap_or(true))
        .filter(|e| {
            if q.is_empty() {
                return true;
            }
            if e.content.to_lowercase().contains(&q) {
                return true;
            }
            e.tags.iter().any(|t| t.to_lowercase().contains(&q))
                || e.kind.as_str().contains(&q)
                || e.id.to_lowercase().contains(&q)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::store::{MemoryEntry, MemoryKind};

    fn entry(id: &str, kind: MemoryKind, content: &str, tags: &[&str]) -> MemoryEntry {
        MemoryEntry {
            id: id.into(),
            kind,
            content: content.into(),
            tags: tags.iter().map(|s| s.to_string()).collect(),
            created_at: 0,
        }
    }

    #[test]
    fn search_by_content() {
        let entries = vec![
            entry("1", MemoryKind::Fact, "JWT uses RS256", &["auth"]),
            entry("2", MemoryKind::Gotcha, "sqlite WAL needs sync", &["db"]),
        ];
        let hits = search_entries(&entries, "jwt", None);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "1");
    }

    #[test]
    fn search_by_tag() {
        let entries = vec![entry("1", MemoryKind::Fact, "hello", &["auth", "security"])];
        let hits = search_entries(&entries, "security", None);
        assert_eq!(hits.len(), 1);
    }

    #[test]
    fn filter_by_kind() {
        let entries = vec![
            entry("1", MemoryKind::Fact, "a", &[]),
            entry("2", MemoryKind::Decision, "b", &[]),
        ];
        let hits = search_entries(&entries, "", Some(&MemoryKind::Decision));
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "2");
    }
}
