use nexus_core::memory::search::search_entries;
use nexus_core::memory::store::{MemoryKind, MemoryStore};

#[test]
fn memory_add_list_search_forget() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("entries.json");
    let mut store = MemoryStore::open(&path).unwrap();

    let e1 = store
        .add(
            MemoryKind::Fact,
            "JWT uses RS256",
            vec!["auth".into()],
        )
        .unwrap();
    let e2 = store
        .add(
            MemoryKind::Gotcha,
            "WAL mode needs fsync on NFS",
            vec!["db".into()],
        )
        .unwrap();

    assert_eq!(store.list().len(), 2);
    assert!(store.get(&e1.id).is_some());

    let hits = search_entries(store.list(), "jwt", None);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, e1.id);

    let hits = search_entries(store.list(), "db", Some(&MemoryKind::Gotcha));
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, e2.id);

    assert!(store.forget(&e1.id).unwrap());
    assert!(!store.forget(&e1.id).unwrap());
    assert_eq!(store.list().len(), 1);

    // Reload persists
    let reloaded = MemoryStore::open(&path).unwrap();
    assert_eq!(reloaded.list().len(), 1);
    assert_eq!(reloaded.list()[0].id, e2.id);
}

#[test]
fn memory_open_missing_file_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing.json");
    let store = MemoryStore::open(&path).unwrap();
    assert!(store.list().is_empty());
}
