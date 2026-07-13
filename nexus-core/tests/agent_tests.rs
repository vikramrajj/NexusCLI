use std::fs;

use nexus_core::agent::provider::MockProvider;
use nexus_core::agent::session::AgentSession;
use nexus_core::agent::tools::{ToolContext, parse_tool_calls, run_tool};
use nexus_core::codegen::indexer::Indexer;
use nexus_core::codegen::store::CodeStore;
use nexus_core::memory::store::{MemoryKind, MemoryStore};

#[test]
fn parse_and_run_graph_search_tool() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("lib.rs"),
        "pub fn alpha() { beta(); }\nfn beta() {}\n",
    )
    .unwrap();
    let db = dir.path().join("g.db");
    let store = CodeStore::open(&db).unwrap();
    Indexer::new(dir.path().to_path_buf())
        .index(&store)
        .unwrap();

    let ctx = ToolContext {
        project_root: dir.path(),
        store: Some(&store),
        memory: None,
    };
    let result = run_tool(&ctx, "graph_search", "alpha").unwrap();
    assert!(
        result.output.contains("alpha"),
        "unexpected: {}",
        result.output
    );
}

#[test]
fn mock_agent_session_answers() {
    let dir = tempfile::tempdir().unwrap();
    let provider = MockProvider {
        reply: "Hello from mock".into(),
    };
    let session = AgentSession {
        provider: &provider,
        project_root: dir.path(),
        store: None,
        memory: None,
        max_tool_rounds: 1,
    };
    let reply = session.run("ping").unwrap();
    assert!(reply.text.contains("Hello from mock"));
}

#[test]
fn tool_loop_with_forced_tool_call() {
    // Provider that first requests a tool, then answers.
    struct TwoStep;
    impl nexus_core::agent::provider::ChatProvider for TwoStep {
        fn complete(
            &self,
            messages: &[nexus_core::agent::provider::ChatMessage],
        ) -> Result<String, nexus_core::error::NexusError> {
            let has_tool = messages.iter().any(|m| {
                m.role == nexus_core::agent::provider::Role::Tool
                    || m.content.contains("[tool")
            });
            if has_tool {
                Ok("Final answer: found it".into())
            } else {
                Ok("TOOL memory_search JWT".into())
            }
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let mem_path = dir.path().join("m.json");
    let mut mem = MemoryStore::open(&mem_path).unwrap();
    mem.add(MemoryKind::Fact, "JWT uses RS256", vec!["auth".into()])
        .unwrap();

    let session = AgentSession {
        provider: &TwoStep,
        project_root: dir.path(),
        store: None,
        memory: Some(&mem),
        max_tool_rounds: 3,
    };
    let reply = session.run("what about jwt?").unwrap();
    assert!(reply.text.contains("Final answer"));
    assert!(!reply.tool_traces.is_empty());
}

#[test]
fn parse_tool_calls_helper() {
    let calls = parse_tool_calls("TOOL graph_impact walk\nnot a tool");
    assert_eq!(calls, vec![("graph_impact".into(), "walk".into())]);
}
