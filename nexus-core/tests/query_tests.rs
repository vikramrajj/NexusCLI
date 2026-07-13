use std::fs;
use std::path::PathBuf;

use nexus_core::codegen::indexer::Indexer;
use nexus_core::codegen::query::{explore_symbol, impact, search_symbols};
use nexus_core::codegen::store::CodeStore;
use tempfile::TempDir;

fn write_file(dir: &TempDir, name: &str, content: &str) {
    let path = dir.path().join(name);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&path, content).unwrap();
}

fn index_fixture() -> (TempDir, CodeStore) {
    let dir = tempfile::tempdir().unwrap();
    write_file(
        &dir,
        "src/lib.rs",
        r#"
pub fn outer() {
    middle();
}
fn middle() {
    inner();
}
fn inner() {}
pub struct Widget;
"#,
    );
    let db = dir.path().join("test.db");
    let store = CodeStore::open(&db).unwrap();
    let indexer = Indexer::new(dir.path().to_path_buf());
    indexer.index(&store).unwrap();
    (dir, store)
}

#[test]
fn test_search_symbols_finds_function() {
    let (_dir, store) = index_fixture();
    let hits = search_symbols(&store, "outer").unwrap();
    assert!(
        hits.iter().any(|s| s.name == "outer"),
        "expected outer in {:?}",
        hits.iter().map(|s| &s.name).collect::<Vec<_>>()
    );
}

#[test]
fn test_explore_returns_callers_and_callees() {
    let (_dir, store) = index_fixture();
    let symbols = store.load_symbols().unwrap();
    let middle = symbols
        .iter()
        .find(|s| s.name == "middle")
        .expect("middle");
    let id = middle.id.expect("id");
    let (sym, callers, callees) = explore_symbol(&store, id).unwrap();
    assert_eq!(sym.name, "middle");
    assert!(
        callers.iter().any(|(_, s)| s.name == "outer"),
        "outer should call middle"
    );
    assert!(
        callees.iter().any(|(_, s)| s.name == "inner"),
        "middle should call inner"
    );
}

#[test]
fn test_impact_walks_upward() {
    let (_dir, store) = index_fixture();
    let symbols = store.load_symbols().unwrap();
    let inner = symbols.iter().find(|s| s.name == "inner").expect("inner");
    let id = inner.id.expect("id");
    let impacted = impact(&store, id, 5).unwrap();
    let names: Vec<&str> = impacted.iter().map(|(s, _)| s.name.as_str()).collect();
    assert!(
        names.contains(&"middle") || names.contains(&"outer"),
        "expected upward impact, got {:?}",
        names
    );
}

#[test]
fn test_indexer_skips_target_and_node_modules() {
    let dir = tempfile::tempdir().unwrap();
    write_file(&dir, "src/main.rs", "fn main() {}");
    write_file(&dir, "target/debug/foo.rs", "fn should_skip() {}");
    write_file(&dir, "node_modules/pkg/index.js", "function skipMe() {}");
    write_file(&dir, ".venv/lib/x.py", "def skip_py(): pass");

    let db = dir.path().join("test.db");
    let store = CodeStore::open(&db).unwrap();
    Indexer::new(dir.path().to_path_buf()).index(&store).unwrap();
    let symbols = store.load_symbols().unwrap();
    assert!(
        symbols.iter().any(|s| s.name == "main"),
        "should index main"
    );
    assert!(
        !symbols.iter().any(|s| s.name == "should_skip"),
        "must not index target/"
    );
    assert!(
        !symbols.iter().any(|s| s.name == "skipMe"),
        "must not index node_modules"
    );
    assert!(
        !symbols.iter().any(|s| s.name == "skip_py"),
        "must not index .venv"
    );
    let _ = PathBuf::from(".");
}
