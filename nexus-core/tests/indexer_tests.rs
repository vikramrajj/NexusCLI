use std::fs;

use nexus_core::codegen::indexer::Indexer;
use nexus_core::codegen::store::CodeStore;
use tempfile::TempDir;

fn write_file(dir: &TempDir, name: &str, content: &str) {
    let path = dir.path().join(name);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&path, content).unwrap();
}

#[test]
fn test_index_rust_project_and_search() {
    let dir = tempfile::tempdir().unwrap();
    write_file(
        &dir,
        "src/lib.rs",
        r#"
pub fn authenticate(token: &str) -> bool {
    validate_token(token)
}
fn validate_token(token: &str) -> bool {
    !token.is_empty()
}
pub struct AuthManager {
    pub keys: Vec<String>,
}
impl AuthManager {
    pub fn new() -> Self {
        AuthManager { keys: vec![] }
    }
    pub fn add_key(&mut self, key: String) {
        self.keys.push(key);
    }
}
"#,
    );

    let store_path = dir.path().join("nexus_code.db");
    let store = CodeStore::open(&store_path).unwrap();
    store.clear().unwrap();

    let indexer = Indexer::new(dir.path().to_path_buf());
    indexer.index(&store).unwrap();

    let symbols = store.load_symbols().unwrap();
    assert!(!symbols.is_empty(), "should find symbols in Rust project");

    let names: Vec<&str> = symbols.iter().map(|s| s.name.as_str()).collect();
    assert!(names.contains(&"authenticate"), "should find authenticate fn");
    assert!(names.contains(&"AuthManager"), "should find AuthManager struct");

    let results = store.search("authenticate").unwrap();
    assert!(!results.is_empty(), "FTS should find authenticate");

    let results_by_kind =
        store.search_by_kind(nexus_core::codegen::graph::SymbolKind::Struct).unwrap();
    assert!(results_by_kind.iter().any(|s| s.name == "AuthManager"));
}

#[test]
fn test_index_call_edges_persist() {
    let dir = tempfile::tempdir().unwrap();
    write_file(
        &dir,
        "main.rs",
        r#"
fn main() {
    setup();
    run();
}
fn setup() { init_logger(); }
fn init_logger() {}
fn run() { process(); }
fn process() {}
"#,
    );

    let store_path = dir.path().join("nexus_code.db");
    let store = CodeStore::open(&store_path).unwrap();
    store.clear().unwrap();

    let indexer = Indexer::new(dir.path().to_path_buf());
    indexer.index(&store).unwrap();

    let edges = store.load_edges().unwrap();
    let calls: Vec<_> = edges
        .iter()
        .filter(|e| e.kind == nexus_core::codegen::graph::EdgeKind::Calls)
        .collect();
    assert!(!calls.is_empty(), "should have call edges");
    assert!(calls.iter().any(|e| e.source_name == "main" && e.target_name == "setup"));
    assert!(calls.iter().any(|e| e.source_name == "main" && e.target_name == "run"));
}

#[test]
fn test_indexer_handles_unknown_files_gracefully() {
    let dir = tempfile::tempdir().unwrap();
    write_file(&dir, "README.md", "# Project\nSome text");
    write_file(&dir, "config.toml", "[build]\ntarget = \"x86_64\"");
    write_file(
        &dir,
        "main.rs",
        "fn main() {}",
    );

    let store_path = dir.path().join("nexus_code.db");
    let store = CodeStore::open(&store_path).unwrap();
    store.clear().unwrap();

    let indexer = Indexer::new(dir.path().to_path_buf());
    indexer.index(&store).unwrap();

    let symbols = store.load_symbols().unwrap();
    assert_eq!(symbols.len(), 1, "should only parse .rs files");
    assert_eq!(symbols[0].kind, nexus_core::codegen::graph::SymbolKind::Function);
}

#[test]
fn test_reindex_clears_old_data() {
    let dir = tempfile::tempdir().unwrap();
    write_file(&dir, "first.rs", "fn first_fn() {}");

    let store_path = dir.path().join("nexus_code.db");
    let store = CodeStore::open(&store_path).unwrap();
    store.clear().unwrap();

    {
        let indexer = Indexer::new(dir.path().to_path_buf());
        indexer.index(&store).unwrap();
    }

    let syms1 = store.load_symbols().unwrap();
    assert_eq!(syms1.len(), 1);

    // Now change the file and reindex
    fs::remove_file(dir.path().join("first.rs")).unwrap();
    write_file(&dir, "second.rs", "fn second_fn() {}");

    {
        let indexer = Indexer::new(dir.path().to_path_buf());
        indexer.index(&store).unwrap();
    }

    let syms2 = store.load_symbols().unwrap();
    assert_eq!(syms2.len(), 1);
    assert_eq!(syms2[0].name, "second_fn");
}

#[test]
fn test_index_multiple_rust_files() {
    let dir = tempfile::tempdir().unwrap();
    write_file(
        &dir,
        "src/models.rs",
        "pub struct User { name: String, age: u32 }",
    );
    write_file(
        &dir,
        "src/handlers.rs",
        "pub fn create_user() -> User { User { name: \"\".into(), age: 0 } }
pub fn delete_user() { }
fn validate() -> bool { true }",
    );

    let store_path = dir.path().join("nexus_code.db");
    let store = CodeStore::open(&store_path).unwrap();
    store.clear().unwrap();

    let indexer = Indexer::new(dir.path().to_path_buf());
    indexer.index(&store).unwrap();

    let symbols = store.load_symbols().unwrap();
    let names: Vec<&str> = symbols.iter().map(|s| s.name.as_str()).collect();
    assert!(names.contains(&"User"));
    assert!(names.contains(&"create_user"));
    assert!(names.contains(&"delete_user"));
    assert!(names.contains(&"validate"));
}
