//! Multi-symbol same-name edge resolution via real indexer path.
//!
//! Import-aware fixtures intentionally place the correct target in a different
//! parent directory so same-parent preference cannot mask broken import matching.

use std::fs;

use nexus_core::codegen::indexer::Indexer;
use nexus_core::codegen::store::CodeStore;

fn write(dir: &std::path::Path, name: &str, content: &str) {
    let path = dir.join(name);
    if let Some(p) = path.parent() {
        fs::create_dir_all(p).unwrap();
    }
    fs::write(path, content).unwrap();
}

#[test]
fn same_file_helper_preferred_over_other_module() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "src/a.rs",
        r#"
fn helper() {}
fn call_local() {
    helper();
}
"#,
    );
    write(
        dir.path(),
        "src/b.rs",
        r#"
fn helper() {}
fn other() {}
"#,
    );

    let db = dir.path().join("g.db");
    let store = CodeStore::open(&db).unwrap();
    Indexer::new(dir.path().to_path_buf()).index(&store).unwrap();

    let symbols = store.load_symbols().unwrap();
    let helpers: Vec<_> = symbols.iter().filter(|s| s.name == "helper").collect();
    assert_eq!(helpers.len(), 2, "expected two helper symbols");

    let call_local = symbols
        .iter()
        .find(|s| s.name == "call_local")
        .expect("call_local");
    let id = call_local.id.expect("id");
    let callees = store.callees(id).unwrap();
    assert_eq!(callees.len(), 1, "call_local should call one helper");
    let (_, target) = &callees[0];
    assert_eq!(target.name, "helper");
    assert_eq!(
        target.file_path,
        std::path::PathBuf::from("src/a.rs"),
        "must resolve to same-file helper, got {:?}",
        target.file_path
    );
}

/// Import-aware resolution must win when candidates live under different parents.
/// Correct target: libs/pipeline.rs. Decoy: other/process.rs (name-stem trap).
/// Call site: apps/main.rs (same-parent matches neither libs nor other).
/// Note: do not put decoy under `vendor/` — indexer hard-skips that dir name.
#[test]
fn import_hint_prefers_pipeline_module_across_dirs() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "libs/pipeline.rs",
        r#"
pub fn process() {}
"#,
    );
    write(
        dir.path(),
        "other/process.rs",
        r#"
pub fn process() {}
"#,
    );
    write(
        dir.path(),
        "apps/main.rs",
        r#"
use crate::pipeline::process;
fn run() {
    process();
}
"#,
    );

    let db = dir.path().join("g.db");
    let store = CodeStore::open(&db).unwrap();
    Indexer::new(dir.path().to_path_buf()).index(&store).unwrap();

    let symbols = store.load_symbols().unwrap();
    let processes: Vec<_> = symbols.iter().filter(|s| s.name == "process").collect();
    assert_eq!(
        processes.len(),
        2,
        "expected two process symbols, got {:?}",
        processes
            .iter()
            .map(|s| s.file_path.display().to_string())
            .collect::<Vec<_>>()
    );

    let run = symbols.iter().find(|s| s.name == "run").expect("run");
    let callees = store.callees(run.id.unwrap()).unwrap();
    assert!(
        !callees.is_empty(),
        "run should have process callee; symbols={:?}",
        symbols
            .iter()
            .map(|s| format!("{}@{}", s.name, s.file_path.display()))
            .collect::<Vec<_>>()
    );
    let (_, target) = &callees[0];
    assert_eq!(target.name, "process");
    assert!(
        target.file_path.to_string_lossy().contains("pipeline"),
        "import crate::pipeline::process must resolve to libs/pipeline.rs, got {:?} (process.rs stem trap)",
        target.file_path
    );
    assert!(
        !target.file_path.to_string_lossy().contains("other"),
        "must not pick other/process.rs"
    );
}
