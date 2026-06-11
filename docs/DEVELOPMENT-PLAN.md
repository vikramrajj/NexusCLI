# Nexus Development — Structured Implementation Plan

## STATE.md — Current State (June 2026)

### Done
- [x] Pillar 1 (File Lens): FileWalker, GitIgnore, TUI, CLI entry, tests
- [x] Workspace structure (nexus-core + nexus)
- [x] 14 tests passing, clippy clean, zero unsafe
- [x] Git pushed to github.com/vikramrajj/NexusCLI

### Pending
- [ ] Pillar 0 (Code Lens): AST-powered code intelligence
- [ ] Pillar 2 (SmartRank): Frecency file intelligence
- [ ] Pillar 3 (Memory Lens): Cross-session memory
- [ ] Pillar 4 (Nexus Agent): Provider-agnostic AI agent

### Active
- [ ] v0.2 — SmartRank implementation

---

## v0.2 — SmartRank: Frecency File Intelligence

### The Loop

```
AUTOMATION: cargo test -p nexus-core --test rank_tests
    │
    ▼
┌─────────────────────────────────────────────────────────┐
│ DISCOVERY: Read STATE.md → pick "ranking tests"        │
├─────────────────────────────────────────────────────────┤
│ IMPLEMENT (TDD Red→Green→Refactor):                     │
│   1. RED: Write tests for ScoreEntry, RankingEngine     │
│   2. GREEN: Minimal code to pass                        │
│   3. REFACTOR: Optimize, add docs, check clippy          │
├─────────────────────────────────────────────────────────┤
│ VERIFY:                                                 │
│   cargo test -p nexus-core --test rank_tests            │
│   cargo clippy -p nexus-core -- -D warnings             │
├─────────────────────────────────────────────────────────┤
│ MEMORY: Update STATE.md with completed items            │
└─────────────────────────────────────────────────────────┘
```

### Implementation Steps (TDD Order)

#### Step 1: Ranking Engine Core (`nexus-core/src/engine/ranking.rs`)

**Test (RED):** `nexus-core/tests/ranking_tests.rs`

1. `test_score_entry_serialization` — ScoreEntry serializes/deserializes to JSON
2. `test_frecency_score_calculation` — score = frequency × 1/(1 + hours_since_last_access)
3. `test_ranking_engine_sorts_by_score_descending` — entries sorted by score
4. `test_ranking_engine_decays_over_time` — older entries have lower scores
5. `test_hot_files_limit` — returns max N hot files
6. `test_empty_store_returns_no_hot_files` — graceful empty state

**Implementation (GREEN):**

```rust
// nexus-core/src/engine/ranking.rs

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// A single entry in the frecency score store.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoreEntry {
    /// Relative path from project root.
    pub path: PathBuf,
    /// Number of times accessed.
    pub frequency: u64,
    /// Timestamp of last access.
    pub last_accessed: SystemTime,
    /// Computed frecency score.
    pub score: f64,
}

/// Manages frecency scoring for files.
pub struct RankingEngine {
    scores: HashMap<PathBuf, ScoreEntry>,
    max_entries: usize,
}

impl RankingEngine {
    pub fn new(max_entries: usize) -> Self
    pub fn record_access(&mut self, path: &Path)
    pub fn compute_score(frequency: u64, last_accessed: SystemTime, now: SystemTime) -> f64
    pub fn hot_files(&self, n: usize) -> Vec<&ScoreEntry>
    pub fn get_score(&self, path: &Path) -> Option<f64>
    pub fn sort_by_rank(&self, entries: &mut [FileEntry])
    pub fn load(path: &Path) -> Result<Self>
    pub fn save(&self, path: &Path) -> Result<()>
}
```

**REFACTOR:** Ensure zero-copy where possible, add `///` docs.

#### Step 2: Score Persistence (`~/.nexus/scores.json`)

**Test:** `test_scores_persist_and_load` — save, load, verify data intact
**Test:** `test_scores_truncate_to_max` — verify max_entries enforcement

#### Step 3: TUI Integration — Hot Files Section

**Test:** None (UI layer — manual verification)

**Implementation:**
- Add `RankingEngine` to `App` state
- On file open/enter: call `ranking_engine.record_access(path)`
- On tree render: prepend "★ Hot Files" section with top 5 entries
- Style hot files with a distinct color (yellow/gold)
- Save scores on quit

#### Step 4: Fuzzy Search Ranking

**Test:** `test_search_sorts_by_frecency` — query returns results ordered by score

**Implementation:**
- Wire `RankingEngine::sort_by_rank` into `FileWalker::search`
- Results with higher frecency appear first

### Files to Create/Modify

| Action | File | Lines (est.) |
|--------|------|-------------|
| CREATE | `nexus-core/src/engine/ranking.rs` | ~120 |
| CREATE | `nexus-core/tests/ranking_tests.rs` | ~100 |
| MODIFY | `nexus-core/src/engine/mod.rs` | +1 |
| MODIFY | `nexus-core/src/ui/app.rs` | ~15 |
| MODIFY | `nexus-core/src/engine/walker.rs` | ~10 |
| MODIFY | `nexus/Cargo.toml` | +1 dep (if needed) |

### L1 Gate Checklist
- [ ] `cargo test -p nexus-core --test ranking_tests` — all pass
- [ ] `cargo clippy -p nexus-core -- -D warnings` — clean
- [ ] Manual: `cargo run -- explore` shows Hot Files section after navigating

---

## v0.3 — Code Lens: AST-Powered Code Intelligence

> See [CODE-LENS-DESIGN.md](./CODE-LENS-DESIGN.md) for full technical design.

### The Loop

```
AUTOMATION: cargo test -p nexus-core --test code_lens_tests
    │
    ▼
┌─────────────────────────────────────────────────────────┐
│ DISCOVERY: Read STATE.md → "code lens tests"            │
├─────────────────────────────────────────────────────────┤
│ IMPLEMENT (TDD Red→Green→Refactor):                     │
│   1. RED: Write tests for tree-sitter parsing            │
│   2. GREEN: Parse Rust/Python/TS source into symbols     │
│   3. RED: Write tests for symbol graph + edges           │
│   4. GREEN: Build call graph, imports, class hierarchy   │
│   5. RED: Write tests for SQLite storage + FTS5          │
│   6. GREEN: Persist + query the graph                    │
│   7. REFACTOR: Add docs, clippy pass                     │
├─────────────────────────────────────────────────────────┤
│ VERIFY:                                                 │
│   cargo test -p nexus-core --test code_lens_tests       │
│   cargo clippy -p nexus-core -- -D warnings             │
├─────────────────────────────────────────────────────────┤
│ MEMORY: Update STATE.md                                 │
└─────────────────────────────────────────────────────────┘
```

### Implementation Steps

#### Phase A: Tree-Sitter Parsing Engine

New deps in `nexus-core/Cargo.toml`:
```toml
tree-sitter = "0.24"
tree-sitter-rust = "0.23"
tree-sitter-typescript = "0.23"
tree-sitter-python = "0.23"
tree-sitter-go = "0.23"
```

**Tests:**
1. `test_parse_rust_function` — extracts function name, params, return type, line numbers
2. `test_parse_rust_impl_block` — extracts methods, self params
3. `test_parse_rust_struct` — extracts fields, visibility
4. `test_parse_ts_function` — extracts TypeScript function/method
5. `test_parse_python_function` — extracts Python def with decorators
6. `test_parse_symbols_from_directory` — parses a multi-file project

**Files to create:**
- `nexus-core/src/codegen/parser.rs` — Language-agnostic tree-sitter wrapper
- `nexus-core/src/codegen/languages/mod.rs` — Language detector + registry
- `nexus-core/src/codegen/languages/rust.rs` — Rust-specific queries
- `nexus-core/src/codegen/languages/typescript.rs` — TS/JS queries
- `nexus-core/src/codegen/languages/python.rs` — Python queries
- `nexus-core/src/codegen/languages/go.rs` — Go queries
- `nexus-core/tests/code_lens/parser_tests.rs` — Parser tests
- `nexus-core/tests/code_lens/fixtures/` — Sample source files for testing

#### Phase B: Symbol Graph + Edge Resolution

**Tests:**
1. `test_build_call_graph` — A calls B, B calls C → edges exist
2. `test_build_inheritance_graph` — Class B extends A, Class C extends B
3. `test_cross_file_imports` — import in file A resolves to definition in file B
4. `test_symbol_search_finds_by_name` — FTS5 query returns correct symbol
5. `test_caller_callee_query` — "who calls function X" returns correct list
6. `test_impact_radius` — "what would break if I change X" returns affected symbols

**Files to create:**
- `nexus-core/src/codegen/graph.rs` — Symbol graph data structure + edge resolution
- `nexus-core/src/codegen/indexer.rs` — Orchestrates parsing → graph building
- `nexus-core/src/codegen/store.rs` — SQLite + FTS5 persistence
- `nexus-core/tests/code_lens/graph_tests.rs` — Graph tests
- `nexus-core/tests/code_lens/store_tests.rs` — Persistence tests

#### Phase C: TUI Integration — Code Graph Pane

**Implementation:**
- Add third pane toggle: "Code Graph" view
- Shows symbol tree (collapsible) alongside file tree
- `/explore <symbol>` — queries code graph, shows callers/callees in preview
- `/search <name>` — FTS5 search across all symbols
- MCP server stub (prep for v0.5)

### L1 Gate Checklist
- [ ] All parser tests pass (Rust, TS, Python, Go)
- [ ] All graph tests pass (call graph, inheritance, imports, search)
- [ ] All store tests pass (persistence, FTS5)
- [ ] `cargo clippy --workspace -- -D warnings` — clean
- [ ] No unsafe blocks
- [ ] Manual: index nexus-core itself, query `FileWalker`, verify callers

### L2 Gate Checklist
- [ ] Index 3+ open source repos (ripgrep, serde, tokio) — no panics
- [ ] Query "who calls X" against real repos — returns valid results
- [ ] Memory usage < 100MB for 10K file repos
- [ ] Parser handles syntax errors gracefully (returns partial results, no crash)

### L3 Gate Checklist
- [ ] Integration test: index nexus-core, query code graph, verify against grep ground truth
- [ ] Performance benchmark: < 5s to index nexus-core itself (~25 files)
- [ ] CI passes

---

## v0.4 — Memory Lens: Cross-Session Intelligence

### The Loop: Same pattern — TDD tests → implementation → clippy → STATE.md

### Phases

**Phase A: Memory Store (`nexus-core/src/memory/store.rs`)**
- CRUD for memory entries (fact, decision, gotcha, pattern)
- JSON storage in `~/.nexus/memory/`
- Tagging + categorization

**Phase B: Memory Search (`nexus-core/src/memory/search.rs`)**
- tantivy full-text search index
- `/memory search "JWT"` — returns ranked results

**Phase C: Memory Capture (`nexus-core/src/memory/capture.rs`)**
- Auto-capture from agent sessions
- `/remember <fact>` — user-seeded
- `/remember --auto` — session summarization

**Phase D: Context Injection (`nexus-core/src/memory/inject.rs`)**
- On session start: top 5 most relevant memories injected
- `/context` — manual injection

**Phase E: TUI Integration**
- `/memory` command in TUI
- Memory browser side panel
- Auto-inject on agent session start

---

## v0.5 — Nexus Agent: Provider-Agnostic AI

### The Loop: Same pattern

### Phases

**Phase A: Provider Abstraction (`nexus-core/src/agent/providers/`)**
- Anthropic provider
- OpenAI provider
- Generic OpenAI-compatible provider
- Model selection + config

**Phase B: Agent Tools (`nexus-core/src/agent/tools.rs`)**
- read_file, write_file, search_code, execute_command
- Tool approval flow (ask-before-run)

**Phase C: Conversation Management (`nexus-core/src/agent/session.rs`)**
- Multi-turn conversation state
- Context window management
- Tool result folding

**Phase D: Agent Commands**
- `/ask "explain this"` — AI explanation
- `/review` — AI code review
- `/fix "the bug"` — AI suggests + applies fix with diff approval
- `/search "auth logic"` — semantic search via agent

**Phase E: TUI Integration**
- Agent chat pane (toggle with Tab)
- Streaming response display
- Diff view with accept/reject

---

## Development Schedule

| Version | Feature | Effort | Status |
|---------|---------|--------|--------|
| v0.1 | File Lens (walker, TUI, CLI) | Complete | ✅ Done |
| v0.2 | SmartRank (frecency) | ~4 hours | ⬜ Pending |
| v0.3 | Code Lens (AST graph) | ~16 hours | ⬜ Pending |
| v0.4 | Memory Lens (cross-session) | ~10 hours | ⬜ Pending |
| v0.5 | Nexus Agent (AI) | ~12 hours | ⬜ Pending |
| v0.6 | Plugin system, MCP server, polish | ~8 hours | ⬜ Pending |
