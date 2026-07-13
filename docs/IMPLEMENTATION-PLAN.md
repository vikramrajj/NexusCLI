# Implementation Plan - Complete the Workspace

## Definition of Done

This plan is **complete** when all of the following are true:

1. `cargo test --workspace` passes
2. `cargo clippy --workspace -- -D warnings` is clean
3. Zero `unsafe` in source
4. Root `README.md` explains Nexus + Burrow
5. `docs/STATE.md` matches reality
6. **Code Lens v0.3 complete**: multi-lang parsers, query engine tests, per-project DB path
7. **Memory Lens v0.4 MVP**: CRUD store, search, CLI `nexus memory`
8. **Agent v0.5 MVP**: OpenAI-compatible provider, tools (read_file, graph_search, graph_explore), CLI `nexus ask`
9. Burrow remains green (no regressions)

## Phase order

```
P0 Stabilization  ->  P1 Code Lens finish  ->  P2 Memory Lens  ->  P3 Agent MVP  ->  P4 Verify
```

### P0 - Stabilization

- Fix clippy unused import
- Root README
- GitHub Actions CI (test + clippy)
- Refresh STATE.md / DEVELOPMENT-PLAN status headers
- Prefer project-local `.nexus/codegraph.db` with fallback to home

### P1 - Code Lens finish

- Add `query_tests` (search, impact, explore)
- Prefer gitignore-aware skips in indexer (expand skip list: `.venv`, `dist`, `build`, `__pycache__`, `vendor`)
- DB path: `project/.nexus/codegraph.db` (create if missing)
- Mark v0.3 complete in STATE

### P2 - Memory Lens MVP

```
nexus-core/src/memory/
  mod.rs
  store.rs    # MemoryEntry { id, kind, content, tags, created_at }
  search.rs   # substring + tag filter (tantivy deferred)
```

CLI:
- `nexus memory add --kind fact "JWT uses RS256"`
- `nexus memory list`
- `nexus memory search JWT`
- `nexus memory forget <id>`

Storage: `~/.nexus/memory/entries.json` (atomic write)

### P3 - Agent MVP

```
nexus-core/src/agent/
  mod.rs
  provider.rs   # trait ChatProvider + OpenAiCompat
  tools.rs      # read_file, graph_search, graph_explore
  session.rs    # tool loop (max N turns)
```

CLI:
- `nexus ask "who calls FileWalker::search?"`
- Env: `NEXUS_API_KEY`, `NEXUS_BASE_URL` (default OpenAI), `NEXUS_MODEL`

Without API key: print a clear error and offline tool-only dry path for tests.

### P4 - Verify

- Full test suite
- Clippy -D warnings
- Smoke: index, graph search, memory add/search, ask --help
- Update STATE.md run log

## Out of scope (explicit)

- MCP server
- File watcher / incremental index
- Full TUI panes for memory/agent (CLI is enough for MVP)
- Burrow feature expansion
- Publishing to crates.io
