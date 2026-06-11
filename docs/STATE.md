# Nexus Development State

> Last updated: 2026-06-11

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
- [x] 14 tests passing, clippy clean, zero unsafe
- [x] Pushed to github.com/vikramrajj/NexusCLI

## v0.2 — SmartRank ✅

- [x] RankingEngine with frecency formula (frequency × 1/(1 + hours_since_last_access))
- [x] ScoreEntry JSON serialization + deserialization
- [x] Score persistence to ~/.nexus/scores.json (atomic write)
- [x] Truncation to max_entries with tiebreaker by last_accessed
- [x] TUI: Hot Files section in file tree (★, yellow style)
- [x] Automatic access recording on EnterDir, QuickLook
- [x] Score save on quit
- [x] 12 ranking tests passing, clippy clean
- [x] Total: 26 tests passing across all modules

## v0.3 — Code Lens 🟡 (Phase A + B done)

- [x] tree-sitter parsing: Rust parser (functions, structs, impls, traits, calls, imports)
- [x] In-memory SymbolGraph with caller/callee resolution
- [x] CodeParser with language auto-detection (.rs, .ts, .py, .go)
- [x] 6 parser unit tests + 4 integration tests = 10 new tests
- [x] SQLite schema: symbols + edges tables with FTS5, triggers, WAL mode
- [x] CodeStore CRUD: insert/load symbols, insert/load edges, clear
- [x] FTS5 full-text search on symbol name, file_path, signature, source
- [x] CodeStore callers/callees queries with JOIN on edges+symbols
- [x] Indexer: walk → parse → store orchestration with ID resolution
- [x] Reindex clears old data for full rebuild semantics
- [x] 9 store tests + 5 indexer tests = 14 new tests
- [ ] TUI: Code Graph pane (Phase C)
- [ ] Python/TypeScript/Go parsers (Phase D)
- [ ] Query engine (search, impact, explore) (Phase E)

## v0.4 — Memory Lens ⬜
Not started.

## v0.5 — Nexus Agent ⬜
Not started.

## Run Log

| Date | Action | Result |
|------|--------|--------|
| 2026-06-11 | v0.1 complete: all tests pass, clippy clean, pushed to GitHub | ✅ |
| 2026-06-11 | v0.2 SmartRank: 12 new tests, Hot Files TUI, score persistence | ✅ |
| 2026-06-11 | v0.3 Phase B: SQLite+FTS5 store + Indexer, 14 new tests, 50 total | ✅ |
