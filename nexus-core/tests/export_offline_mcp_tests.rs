//! Graph JSON export, offline agent, and MCP handler integration tests.

use std::fs;
use std::path::Path;

use nexus_core::agent::session::OfflineAgentSession;
use nexus_core::agent::tools::{run_tool, ToolContext};
use nexus_core::codegen::export::{export_explore, export_pack, export_search};
use nexus_core::codegen::indexer::Indexer;
use nexus_core::codegen::store::CodeStore;
use nexus_core::mcp::{args_map, dispatch, handle_tools_call, list_tools, McpContext};
use nexus_core::memory::store::{MemoryKind, MemoryStore};
use serde_json::json;

fn write(dir: &Path, name: &str, content: &str) {
    let path = dir.join(name);
    if let Some(p) = path.parent() {
        fs::create_dir_all(p).unwrap();
    }
    fs::write(path, content).unwrap();
}

fn fixture() -> (tempfile::TempDir, CodeStore, MemoryStore) {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "src/lib.rs",
        r#"
pub fn authenticate(token: &str) -> bool {
    validate_token(token)
}
fn validate_token(token: &str) -> bool {
    !token.is_empty()
}
"#,
    );
    let db = dir.path().join("g.db");
    let store = CodeStore::open(&db).unwrap();
    Indexer::new(dir.path().to_path_buf()).index(&store).unwrap();

    let mem = MemoryStore::open_project(dir.path()).unwrap();
    let mut mem = mem;
    mem.add(
        MemoryKind::Fact,
        "Auth uses bearer tokens",
        vec!["auth".into()],
    )
    .unwrap();

    (dir, store, mem)
}

#[test]
fn export_search_contains_symbol_name() {
    let (_dir, store, _) = fixture();
    let v = export_search(&store, "authenticate").unwrap();
    let s = v.to_string();
    assert!(s.contains("authenticate"), "{}", s);
    assert_eq!(v["kind"], "search");
    assert!(v["count"].as_u64().unwrap() >= 1);
}

#[test]
fn export_explore_and_pack() {
    let (_dir, store, _) = fixture();
    let ex = export_explore(&store, "authenticate").unwrap();
    assert_eq!(ex["kind"], "explore");
    assert_eq!(ex["symbol"]["name"], "authenticate");

    let pack = export_pack(&store, "validate_token", 3).unwrap();
    assert_eq!(pack["kind"], "pack");
    assert!(pack["explore"]["symbol"]["name"]
        .as_str()
        .unwrap()
        .contains("validate"));
}

#[test]
fn offline_agent_answers_without_api_key() {
    let (dir, store, mem) = fixture();
    // Ensure no accidental key path is required
    std::env::remove_var("NEXUS_API_KEY");

    let session = OfflineAgentSession {
        project_root: dir.path(),
        store: Some(&store),
        memory: Some(&mem),
    };
    let reply = session
        .run("who calls authenticate and what about auth?")
        .unwrap();
    assert!(
        reply.text.contains("Offline") || reply.text.contains("authenticate") || reply.text.contains("Auth"),
        "got: {}",
        reply.text
    );
    assert!(
        !reply.tool_traces.is_empty(),
        "offline path must run tools"
    );
}

#[test]
fn read_file_tool_rejects_outside_root() {
    let (dir, store, _) = fixture();
    let ctx = ToolContext {
        project_root: dir.path(),
        store: Some(&store),
        memory: None,
    };
    let err = run_tool(&ctx, "read_file", "/etc/passwd");
    assert!(err.is_err(), "must refuse path outside project root");
}

#[test]
fn mcp_list_and_graph_search_handler() {
    let (dir, store, mem) = fixture();
    let tools = list_tools();
    let arr = tools["tools"].as_array().unwrap();
    assert!(arr.iter().any(|t| t["name"] == "graph_search"));
    assert!(arr.iter().any(|t| t["name"] == "memory_search"));

    let ctx = McpContext {
        project_root: dir.path(),
        store: Some(&store),
        memory: Some(&mem),
    };
    let result = handle_tools_call(&ctx, "graph_search", &args_map(&[("query", "authenticate")]))
        .unwrap();
    let text = result["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("authenticate"), "{}", text);

    let mem_result =
        handle_tools_call(&ctx, "memory_search", &args_map(&[("query", "bearer")])).unwrap();
    let mem_text = mem_result["content"][0]["text"].as_str().unwrap();
    assert!(
        mem_text.to_lowercase().contains("auth") || mem_text.contains("bearer"),
        "{}",
        mem_text
    );

    let req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "graph_search",
            "arguments": { "query": "validate_token" }
        }
    });
    let resp = dispatch(&ctx, &req);
    assert_eq!(resp["jsonrpc"], "2.0");
    assert!(
        resp["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("validate"),
        "{:?}",
        resp
    );
}

#[test]
fn project_memory_isolated_from_other_path() {
    let dir_a = tempfile::tempdir().unwrap();
    let dir_b = tempfile::tempdir().unwrap();
    let mut a = MemoryStore::open_project(dir_a.path()).unwrap();
    a.add(MemoryKind::Fact, "only in A", vec![]).unwrap();
    let b = MemoryStore::open_project(dir_b.path()).unwrap();
    assert!(b.list().is_empty());
    assert_eq!(a.list().len(), 1);
}
