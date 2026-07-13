# Nexus Workspace - Thorough Analysis

> Generated: 2026-07-13 | Scope: `/home/vikram/development/CLI`

## 1. Project Build Idea

This workspace contains **two complementary CLI products** in one Rust Cargo workspace:

| Product | One-liner | Status |
|---------|-----------|--------|
| **Nexus** | AI-native terminal workspace: file explorer + AST code graph + frecency + (planned) memory + agent | v0.1-v0.3 largely built; v0.4-v0.5 missing |
| **Burrow** | Mole-inspired Linux system cleaner (caches, disk, purge, optimize, status) | Feature-complete MVP |

### Nexus vision (the "build idea")

Every AI coding session burns tokens on **discovery** (grep/glob/read). Tools like CodeGraph prove that pre-built AST graphs cut tool calls ~58% and tokens ~47%. Nexus's thesis:

> Index your code once, remember what you care about, surface it intelligently, and help you understand it - regardless of which LLM you prefer - in one terminal window.

**Five pillars:**
0. **Code Lens** - tree-sitter symbol graph in SQLite+FTS5
1. **File Lens** - async walker, gitignore, dual-pane TUI
2. **SmartRank** - frecency (frequency x recency decay)
3. **Memory Lens** - cross-session facts/decisions/gotchas
4. **Nexus Agent** - provider-agnostic AI that queries the graph

### Burrow vision

Linux port of [Mole](https://github.com/tw93/mole): clean caches, analyze disk, optimize services, purge build artifacts, show system health - safety-first (protected paths, dry-run, confirmations, op log).

---

## 2. What Is Good

### Architecture and language choice

| Decision | Why it is good |
|----------|----------------|
| **Rust (edition 2021)** | Single static binary, no runtime, memory safety without GC pauses, excellent CLI ecosystem (clap, ratatui, tokio) |
| **Workspace split** (`nexus-core` lib + `nexus` bin + `burrow` bin) | Testable library core, thin CLIs, independent release cadence |
| **Zero `unsafe`** | Matches stated convention; easier review |
| **SQLite + FTS5 for code graph** | Zero external services, portable, good enough for 10K-file repos |
| **tree-sitter** | Incremental-friendly AST, multi-language without writing full parsers |
| **JSON for scores/history** | Human-debuggable, atomic write patterns already present |
| **thiserror (lib) + anyhow (CLI)** | Correct layering of error ergonomics |

### Nexus implementation quality

- **File Lens works**: recursive walker, gitignore via globset, dual-pane ratatui TUI, quick-look, vim keys, `/` filter
- **SmartRank works**: frecency formula, persistence to `~/.nexus/scores.json`, Hot Files section in TUI
- **Code Lens works end-to-end**:
  - Parsers for Rust, TypeScript/JS, Python, Go (with unit tests)
  - Indexer walk -> parse -> resolve edges by name -> SQLite
  - Query: search, callers, callees, impact BFS, file symbols
  - CLI: `nexus index`, `graph search|callers|callees|impact|file`, `hot`
  - TUI Code Graph pane (Tab): search, detail with callers/callees, `r` reindex
- **Smoke verified**: indexing `nexus-core` -> **441 symbols, 378 edges**; FTS search finds `FileWalker`
- **Test suite strong**: ~105 tests green (unit + integration)

### Burrow implementation quality

- Full command surface: clean, optimize, analyze, status, purge, installer, history
- Interactive menu + TUIs (analyze, status)
- JSON output for scripting (`status --json`, `analyze --json`)
- Safety module with protected system/home paths
- Dry-run and confirm flags
- 27 feature tests + unit tests with isolated `HOME` under `target/test-homes/`
- Good README for a single-crate product

### Process / documentation

- Holistic plan, Code Lens design, LOOP/TDD conventions, SKILL.md module map
- TDD culture visible in test files
- Clear product differentiation vs Yazi, Claude Code, CodeGraph

---

## 3. What Needs Improvement

### Critical / product-blocking

| Issue | Severity | Notes |
|-------|----------|-------|
| **No root README** | High | Repo has no front door; GitHub visitors only see crates |
| **STATE.md stale** | High | Still claims Phase D/E pending; multi-lang parsers and query engine already exist |
| **Clippy fails with `-D warnings`** | High | Unused `GlobSet` import in `walker.rs` |
| **Large uncommitted work** | High | Multi-lang parsers, query, TUI code_graph, burrow entirely untracked vs `origin/master` |
| **v0.4 Memory Lens missing** | High | Core differentiator vs file managers |
| **v0.5 Agent missing** | High | Without agent, Code Lens is "smart ctags", not the full vision |

### Code Lens technical debt

| Gap | Why it matters |
|-----|----------------|
| **Full reindex only** | No incremental / mtime-based reindex; large monorepos will feel slow |
| **No file watcher** | Design doc lists `notify`; not implemented |
| **Name-based edge resolution** | Ambiguous symbols pick first match; cross-module false edges |
| **No per-project DB** | Single `~/.nexus/codegraph.db` - indexing project A then B overwrites |
| **Indexer ignores .gitignore** | Only skips `.git`, `target`, `node_modules` |
| **No impact/explore integration tests** | query.rs exists; thin test coverage |
| **JS uses TypeScript grammar only** | Acceptable approx; pure JS may misparse some constructs |
| **No indexes on edges/symbols in schema** | Design doc has indexes; schema partially omits them |

### TUI / UX

| Gap | Notes |
|-----|-------|
| Filter mode doesn't wire NexusCompleter | Completer exists but unused in filter input |
| No in-TUI memory/agent panes | Planned, not built |
| Status bar shows em-dash unicode | Project taste prefers ASCII in some contexts |
| Code graph DB is global | TUI index of one project pollutes another's view |

### Burrow

| Gap | Notes |
|-----|-------|
| Unrelated product in same git repo without root narrative | Confusing unless dual-product is intentional |
| `optimize` can touch system services | Needs clear docs about sudo/root expectations |
| No CI | Neither product has GitHub Actions |

### Tooling / packaging

- No CI workflow
- No `cargo install` docs at root
- No version strategy (both crates at 0.1.0)
- rustyline in nexus Cargo.toml appears unused (clap-driven CLI)
- Docs still mark SmartRank/Code Lens as pending in DEVELOPMENT-PLAN.md header

---

## 4. Technology Rationale (what we keep vs change)

| Layer | Choice | Why keep / why not switch |
|-------|--------|---------------------------|
| Language | **Rust** | Matches performance goals for indexing; one binary ships to users; no Node/Python install tax |
| TUI | **ratatui + crossterm** | De-facto Rust standard; already integrated in both products |
| Async | **tokio** | File I/O concurrency for walker; consistent with ecosystem |
| Parsing | **tree-sitter** | Best cost/quality for multi-lang symbols; not as deep as rust-analyzer but far lighter |
| Graph store | **SQLite+FTS5 (rusqlite bundled)** | Self-contained; avoid Neo4j/Kuzu for a CLI |
| Memory store | **JSON files + optional FTS later** | v0.4: keep JSON for simplicity; tantivy only if memory corpus grows large |
| Agent HTTP | **reqwest + OpenAI-compatible JSON** | One client talks to OpenAI, Groq, Ollama, LM Studio, OpenRouter |
| Config | **JSON under ~/.nexus and ~/.config/burrow** | Already established; TOML optional later |
| Tests | **cargo test integration tests + tempfile** | Stay with this; no need for criterion yet |

**Explicit non-goals for this completion pass:**
- MCP server (defer to v0.6)
- Plugin system
- Full semantic embeddings
- macOS/Windows polish for Burrow (Linux-first is fine)

---

## 5. Risk Assessment

1. **Scope creep** - Full agent + memory + MCP is months of work if overbuilt. Ship MVPs.
2. **Edge quality** - Name-only resolution will produce wrong call graphs on large codebases; document as known limitation.
3. **Destructive Burrow ops** - Safety module is good; keep dry-run defaults culture and tests.
4. **Repo identity** - Two products: document clearly so neither looks like a half-finished side quest.

---

## 6. Verdict

**Foundation is strong.** Nexus File Lens + SmartRank + Code Lens form a coherent, working core with real multi-language indexing. Burrow is a solid standalone Linux cleaner.

**The gap to "product"** is: polish + docs + CI, finish Code Lens quality items (per-project DB, query tests), implement Memory Lens, and ship a thin but real Agent that uses the code graph. That closes the five-pillar story without boiling the ocean.
