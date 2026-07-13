# Nexus Development State

> Last updated: 2026-07-13

## v0.1 — File Lens ✅

- [x] FileWalker with recursive async traversal
- [x] GitIgnore filter (globset)
- [x] Dual-pane ratatui TUI
- [x] Quick-look preview (Space key)
- [x] Vim navigation (j/k/h/l)
- [x] NexusCompleter (fuzzy matching)
- [x] NexusHinter (history prediction)
- [x] PersistentHistory (JSON atomic writes)
- [x] CLI: explore, search, inspect subcommands
- [x] Tests passing, clippy clean, zero unsafe

## v0.2 — SmartRank ✅

- [x] RankingEngine with frecency formula
- [x] ScoreEntry JSON serialization + persistence (`~/.nexus/scores.json`)
- [x] Truncation to max_entries
- [x] TUI Hot Files section
- [x] Access recording on EnterDir / QuickLook
- [x] Score save on quit
- [x] Ranking integration tests

## v0.3 — Code Lens ✅

- [x] tree-sitter parsers: Rust, TypeScript/JS, Python, Go
- [x] In-memory SymbolGraph + caller/callee resolution
- [x] SQLite schema (symbols, edges, FTS5, indexes, WAL)
- [x] CodeStore CRUD + FTS5 search + callers/callees
- [x] Indexer with expanded skip dirs (target, node_modules, .venv, etc.)
- [x] Query engine: search, explore, impact
- [x] Per-project DB: `<root>/.nexus/codegraph.db`
- [x] TUI Code Graph pane (Tab, search, detail, reindex)
- [x] CLI: `index`, `graph search|callers|callees|impact|file`
- [x] Query + multi-lang unit tests

## v0.4 — Memory Lens ✅

- [x] MemoryStore (JSON at `~/.nexus/memory/entries.json`)
- [x] Kinds: fact, decision, gotcha, pattern, note
- [x] Substring/tag search
- [x] CLI: `nexus memory add|list|search|forget`
- [x] Integration tests

## v0.5 — Nexus Agent ✅ (MVP)

- [x] ChatProvider trait + OpenAI-compatible HTTP client (reqwest)
- [x] Tools: graph_search, graph_explore, graph_impact, read_file, memory_search
- [x] Tool loop session (max rounds)
- [x] CLI: `nexus ask "..." ` (`NEXUS_API_KEY`, `NEXUS_BASE_URL`, `NEXUS_MODEL`)
- [x] Mock provider + tool-loop tests

## Burrow ✅ (Linux cleaner MVP)

- [x] clean, optimize, analyze, status, purge, installer, history
- [x] Safety module, dry-run, feature tests

## Deferred (v0.6+)

- [ ] MCP server
- [ ] Incremental / watched reindex
- [ ] Full TUI panes for memory + agent chat
- [ ] Plugin system

## Run Log

| Date | Action | Result |
|------|--------|--------|
| 2026-06-11 | v0.1 File Lens | ✅ |
| 2026-06-11 | v0.2 SmartRank | ✅ |
| 2026-06-11 | v0.3 Phase B store+indexer | ✅ |
| 2026-06-14 | v0.3 Phase C TUI Code Graph | ✅ |
| 2026-07-13 | Analysis + plan; multi-lang confirmed; per-project DB | ✅ |
| 2026-07-13 | v0.3 complete (query tests, indexes, skips) | ✅ |
| 2026-07-13 | v0.4 Memory Lens MVP | ✅ |
| 2026-07-13 | v0.5 Agent MVP | ✅ |
| 2026-07-13 | Root README, CI, clippy -D warnings clean | ✅ |
