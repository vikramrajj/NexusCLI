use std::path::PathBuf;

use nexus_core::codegen::graph::{Edge, EdgeKind, Language, Symbol, SymbolKind, Visibility};
use nexus_core::codegen::store::CodeStore;

fn make_symbol(name: &str, kind: SymbolKind, file: &str) -> Symbol {
    Symbol {
        id: None,
        name: name.to_string(),
        kind,
        file_path: PathBuf::from(file),
        line_start: 0,
        line_end: 1,
        col_start: 0,
        col_end: 10,
        visibility: Visibility::Public,
        parent_name: None,
        signature: format!("fn {}()", name),
        language: Language::Rust,
        source: format!("fn {}() {{}}", name),
    }
}

fn make_edge(source: &str, target: &str, kind: EdgeKind) -> Edge {
    Edge {
        id: None,
        source_id: None,
        target_id: None,
        source_name: source.to_string(),
        target_name: target.to_string(),
        kind,
        file_path: Some(PathBuf::from("test.rs")),
    }
}

#[test]
fn test_store_open_and_clear() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");

    let store = CodeStore::open(&path).unwrap();
    assert!(path.exists());

    store.clear().unwrap();
}

#[test]
fn test_insert_and_load_symbols() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let store = CodeStore::open(&path).unwrap();
    store.clear().unwrap();

    let symbols = vec![
        make_symbol("authenticate", SymbolKind::Function, "src/auth.rs"),
        make_symbol("validate_token", SymbolKind::Function, "src/auth.rs"),
        make_symbol("AuthManager", SymbolKind::Struct, "src/auth.rs"),
    ];

    let ids = store.insert_symbols(&symbols).unwrap();
    assert_eq!(ids.len(), 3);
    assert!(ids[0] > 0);
    assert!(ids[1] > 0);
    assert!(ids[2] > 0);

    let loaded = store.load_symbols().unwrap();
    assert_eq!(loaded.len(), 3);

    let names: Vec<&str> = loaded.iter().map(|s| s.name.as_str()).collect();
    assert!(names.contains(&"authenticate"));
    assert!(names.contains(&"validate_token"));
    assert!(names.contains(&"AuthManager"));

    for s in &loaded {
        assert!(s.id.is_some());
        assert_eq!(s.language, Language::Rust);
    }
}

#[test]
fn test_insert_and_load_edges() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let store = CodeStore::open(&path).unwrap();
    store.clear().unwrap();

    let symbols = vec![
        make_symbol("main", SymbolKind::Function, "main.rs"),
        make_symbol("setup", SymbolKind::Function, "main.rs"),
    ];
    let symbol_ids = store.insert_symbols(&symbols).unwrap();

    let mut edge = make_edge("main", "setup", EdgeKind::Calls);
    edge.source_id = Some(symbol_ids[0]);
    edge.target_id = Some(symbol_ids[1]);

    let edge_ids = store.insert_edges(&[edge]).unwrap();
    assert_eq!(edge_ids.len(), 1);
    assert!(edge_ids[0] > 0);

    let loaded = store.load_edges().unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].source_name, "main");
    assert_eq!(loaded[0].target_name, "setup");
}

#[test]
fn test_fts5_search_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let store = CodeStore::open(&path).unwrap();
    store.clear().unwrap();

    let symbols = vec![
        make_symbol("authenticate_user", SymbolKind::Function, "src/auth.rs"),
        make_symbol("validate_session", SymbolKind::Function, "src/auth.rs"),
        make_symbol("login_handler", SymbolKind::Function, "src/handler.rs"),
    ];
    store.insert_symbols(&symbols).unwrap();

    let results = store.search("auth").unwrap();
    assert!(!results.is_empty());
    let names: Vec<&str> = results.iter().map(|s| s.name.as_str()).collect();
    assert!(names.contains(&"authenticate_user"));
    // validate_session has 'auth' in file path, so FTS on path should also match
}

#[test]
fn test_fts5_search_file_path() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let store = CodeStore::open(&path).unwrap();
    store.clear().unwrap();

    let symbols = vec![
        make_symbol("render", SymbolKind::Function, "src/ui/render.rs"),
        make_symbol("process", SymbolKind::Function, "src/engine/process.rs"),
    ];
    store.insert_symbols(&symbols).unwrap();

    let results = store.search("ui").unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].name, "render");
}

#[test]
fn test_callers_query() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let store = CodeStore::open(&path).unwrap();
    store.clear().unwrap();

    let symbols = vec![
        make_symbol("outer", SymbolKind::Function, "lib.rs"),
        make_symbol("inner", SymbolKind::Function, "lib.rs"),
        make_symbol("core", SymbolKind::Function, "lib.rs"),
    ];
    let ids = store.insert_symbols(&symbols).unwrap();

    let mut e1 = make_edge("outer", "inner", EdgeKind::Calls);
    e1.source_id = Some(ids[0]);
    e1.target_id = Some(ids[1]);

    let mut e2 = make_edge("inner", "core", EdgeKind::Calls);
    e2.source_id = Some(ids[1]);
    e2.target_id = Some(ids[2]);

    store.insert_edges(&[e1, e2]).unwrap();

    let callers_of_core = store.callers(ids[2]).unwrap();
    assert_eq!(callers_of_core.len(), 1);
    assert_eq!(callers_of_core[0].0.source_name, "inner");
    assert_eq!(callers_of_core[0].1.name, "inner");
}

#[test]
fn test_callees_query() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let store = CodeStore::open(&path).unwrap();
    store.clear().unwrap();

    let symbols = vec![
        make_symbol("outer", SymbolKind::Function, "lib.rs"),
        make_symbol("inner", SymbolKind::Function, "lib.rs"),
        make_symbol("core", SymbolKind::Function, "lib.rs"),
    ];
    let ids = store.insert_symbols(&symbols).unwrap();

    let mut e1 = make_edge("outer", "inner", EdgeKind::Calls);
    e1.source_id = Some(ids[0]);
    e1.target_id = Some(ids[1]);

    let mut e2 = make_edge("inner", "core", EdgeKind::Calls);
    e2.source_id = Some(ids[1]);
    e2.target_id = Some(ids[2]);

    store.insert_edges(&[e1, e2]).unwrap();

    let callees_of_outer = store.callees(ids[0]).unwrap();
    assert_eq!(callees_of_outer.len(), 1);
    assert_eq!(callees_of_outer[0].0.target_name, "inner");
    assert_eq!(callees_of_outer[0].1.name, "inner");
}

#[test]
fn test_reopen_persists_data() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");

    {
        let store = CodeStore::open(&path).unwrap();
        store.clear().unwrap();
        let syms = vec![make_symbol("data_fetcher", SymbolKind::Function, "src/data.rs")];
        store.insert_symbols(&syms).unwrap();
    }

    {
        let store = CodeStore::open(&path).unwrap();
        let loaded = store.load_symbols().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "data_fetcher");
    }
}

#[test]
fn test_search_symbol_kind() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let store = CodeStore::open(&path).unwrap();
    store.clear().unwrap();

    let symbols = vec![
        make_symbol("UserStruct", SymbolKind::Struct, "src/models.rs"),
        make_symbol("create_user", SymbolKind::Function, "src/models.rs"),
        make_symbol("UserInterface", SymbolKind::Interface, "src/models.rs"),
    ];
    store.insert_symbols(&symbols).unwrap();

    let structures = store.search_by_kind(SymbolKind::Struct).unwrap();
    assert_eq!(structures.len(), 1);
    assert_eq!(structures[0].name, "UserStruct");
}
