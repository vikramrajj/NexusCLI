//! Incremental reindex + gitignore-aware indexing tests.

use std::fs;

use nexus_core::codegen::indexer::{Indexer, IndexOptions};
use nexus_core::codegen::store::CodeStore;

fn write(dir: &std::path::Path, name: &str, content: &str) {
    let path = dir.join(name);
    if let Some(p) = path.parent() {
        fs::create_dir_all(p).unwrap();
    }
    fs::write(path, content).unwrap();
}

#[test]
fn second_index_reuses_unchanged_files() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "src/lib.rs",
        "pub fn alpha() { beta(); }\nfn beta() {}\n",
    );

    let db = dir.path().join("g.db");
    let store = CodeStore::open(&db).unwrap();
    let indexer = Indexer::new(dir.path().to_path_buf());

    let first = indexer.index(&store).unwrap();
    assert!(!first.reused, "first index must parse");
    assert!(first.files_parsed >= 1);
    assert_eq!(first.files_skipped, 0);
    assert!(first.symbols >= 2);

    let second = indexer.index(&store).unwrap();
    assert!(second.reused, "unchanged sources must reuse DB");
    assert_eq!(second.files_parsed, 0);
    assert_eq!(second.files_skipped, first.files_seen);
    assert_eq!(second.symbols, first.symbols);
    assert_eq!(second.edges, first.edges);

    // Force rebuild parses again
    let forced = indexer
        .index_with_options(&store, IndexOptions { force: true })
        .unwrap();
    assert!(!forced.reused);
    assert!(forced.files_parsed >= 1);
}

#[test]
fn gitignore_paths_are_not_indexed() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".gitignore", "ignored/\n*.skip.rs\n");
    write(dir.path(), "src/main.rs", "fn main() {}\n");
    write(dir.path(), "ignored/secret.rs", "fn secret_fn() {}\n");
    write(dir.path(), "src/tmp.skip.rs", "fn skip_me() {}\n");

    let db = dir.path().join("g.db");
    let store = CodeStore::open(&db).unwrap();
    Indexer::new(dir.path().to_path_buf()).index(&store).unwrap();

    let symbols = store.load_symbols().unwrap();
    let names: Vec<_> = symbols.iter().map(|s| s.name.as_str()).collect();
    assert!(names.contains(&"main"), "should index main: {:?}", names);
    assert!(
        !names.contains(&"secret_fn"),
        "gitignored dir must not be indexed: {:?}",
        names
    );
    assert!(
        !names.contains(&"skip_me"),
        "gitignored pattern must not be indexed: {:?}",
        names
    );
}

#[test]
fn change_triggers_reparse() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.rs", "fn one() {}\n");
    let db = dir.path().join("g.db");
    let store = CodeStore::open(&db).unwrap();
    let indexer = Indexer::new(dir.path().to_path_buf());
    indexer.index(&store).unwrap();

    write(dir.path(), "a.rs", "fn one() {}\nfn two() {}\n");
    let stats = indexer.index(&store).unwrap();
    assert!(!stats.reused);
    assert!(stats.files_parsed >= 1);
    let names: Vec<_> = store
        .load_symbols()
        .unwrap()
        .iter()
        .map(|s| s.name.clone())
        .collect();
    assert!(names.iter().any(|n| n == "two"), "{:?}", names);
}
