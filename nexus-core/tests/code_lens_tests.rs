use nexus_core::codegen::graph::SymbolGraph;
use nexus_core::codegen::parser::CodeParser;
use std::fs;
use tempfile::TempDir;

fn write_file(dir: &TempDir, name: &str, content: &str) {
    let path = dir.path().join(name);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&path, content).unwrap();
}

#[test]
fn test_index_rust_project_finds_symbols() {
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

    let mut graph = SymbolGraph::new();
    let mut parser = CodeParser::new();

    for entry in walkdir::WalkDir::new(dir.path())
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let source = fs::read_to_string(path).unwrap();
        let (symbols, edges) = parser.parse_file(path, &source).unwrap();
        graph.symbols.extend(symbols);
        graph.edges.extend(edges);
    }

    // Verify symbols found
    let auth = graph.find_by_name("authenticate");
    assert!(!auth.is_empty(), "should find authenticate function");
    assert_eq!(auth[0].kind, nexus_core::codegen::graph::SymbolKind::Function);

    let auth_mgr = graph.find_by_name("AuthManager");
    assert!(!auth_mgr.is_empty(), "should find AuthManager struct");

    let new_method = graph.find_by_name("new");
    assert!(!new_method.is_empty(), "should find 'new' method");
}

#[test]
fn test_call_graph_edges_created() {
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

    let mut graph = SymbolGraph::new();
    let mut parser = CodeParser::new();

    for entry in walkdir::WalkDir::new(dir.path())
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let source = fs::read_to_string(path).unwrap();
        let (symbols, edges) = parser.parse_file(path, &source).unwrap();
        graph.symbols.extend(symbols);
        graph.edges.extend(edges);
    }

    let calls: Vec<&nexus_core::codegen::graph::Edge> = graph
        .edges
        .iter()
        .filter(|e| e.kind == nexus_core::codegen::graph::EdgeKind::Calls)
        .collect();

    assert!(!calls.is_empty(), "should find call edges");
    assert!(calls.iter().any(|e| e.source_name == "main" && e.target_name == "setup"));
    assert!(calls.iter().any(|e| e.source_name == "main" && e.target_name == "run"));
}

#[test]
fn test_symbol_graph_caller_callee_queries() {
    let dir = tempfile::tempdir().unwrap();
    write_file(
        &dir,
        "lib.rs",
        r#"
fn outer() { inner(); }
fn inner() { core(); }
fn core() {}
"#,
    );

    let mut graph = SymbolGraph::new();
    let mut parser = CodeParser::new();

    for entry in walkdir::WalkDir::new(dir.path())
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let source = fs::read_to_string(path).unwrap();
        let (symbols, edges) = parser.parse_file(path, &source).unwrap();
        graph.symbols.extend(symbols);
        graph.edges.extend(edges);
    }

    // Find 'outer' symbol and its callees
    let outer_syms = graph.find_exact("outer");
    assert_eq!(outer_syms.len(), 1);

    let callees = graph.callees(outer_syms[0]);
    assert!(!callees.is_empty(), "outer should call inner");
    assert!(callees.iter().any(|e| e.target_name == "inner"));

    // Find 'core' symbol and its callers
    let core_syms = graph.find_exact("core");
    assert_eq!(core_syms.len(), 1);

    let callers = graph.callers(core_syms[0]);
    assert!(!callers.is_empty(), "core should be called by inner");
    assert!(callers.iter().any(|e| e.source_name == "inner"));
}

#[test]
fn test_import_symbols_captured() {
    let dir = tempfile::tempdir().unwrap();
    write_file(
        &dir,
        "main.rs",
        "use std::fs;\nuse std::path::PathBuf;\nfn main() {}",
    );

    let mut parser = CodeParser::new();
    let source = fs::read_to_string(dir.path().join("main.rs")).unwrap();
    let (symbols, _) = parser.parse_file(&dir.path().join("main.rs"), &source).unwrap();

    let imports: Vec<_> = symbols
        .iter()
        .filter(|s| s.kind == nexus_core::codegen::graph::SymbolKind::Import)
        .collect();
    assert_eq!(imports.len(), 2);
}
