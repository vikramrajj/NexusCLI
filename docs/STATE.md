# Nexus Development State

> Last updated: 2026-07-13 (Tier-1/2 quality pass)

## v0.1 — File Lens ✅

- [x] FileWalker with recursive async traversal
- [x] GitIgnore filter (globset)
- [x] Dual-pane ratatui TUI
- [x] Quick-look preview, vim keys, filter, completer/hinter/history
- [x] CLI: explore, search, inspect
- [x] Frecency-ranked `nexus search` (default; `--no-rank` to disable)

## v0.2 — SmartRank ✅

- [x] RankingEngine frecency + `~/.nexus/scores.json`
- [x] TUI Hot Files; access on EnterDir / QuickLook
- [x] Wired into CLI file search ranking

## v0.3 — Code Lens ✅

- [x] tree-sitter: Rust, TypeScript/JS, Python, Go
- [x] SQLite + FTS5 + indexes + WAL
- [x] Query: search, explore, impact, callers/callees
- [x] Per-project DB: `<root>/.nexus/codegraph.db`
- [x] TUI Code Graph pane
- [x] **Incremental reindex** via content fingerprints (`reused=true` when unchanged)
- [x] **`.gitignore`-aware** discovery (plus hard-coded skip dirs)
- [x] **Edge resolution**: same-file, same-dir, import-hint preference
- [x] **JSON export**: `nexus graph export --kind search|explore|impact|pack`

## v0.4 — Memory Lens ✅

- [x] MemoryStore kinds: fact, decision, gotcha, pattern, note
- [x] Global `~/.nexus/memory/` and **project** `<root>/.nexus/memory/`
- [x] CLI: `nexus memory add|list|search|forget` with `-d` / `--global`

## v0.5 — Nexus Agent ✅

- [x] OpenAI-compatible provider + tool loop
- [x] Tools: graph_search, graph_explore, graph_impact, read_file, memory_search
- [x] **Offline mode**: `nexus ask --offline` (no API key)
- [x] Path sandbox: `read_file` rejects escapes outside project root

## MCP surface ✅

- [x] `nexus mcp` stdio JSON-RPC: initialize, tools/list, tools/call, ping
- [x] Tools: graph_search, graph_explore, graph_impact, memory_search
- [x] Handlers share agent `run_tool` core logic

## Burrow ✅

- [x] clean, optimize, analyze, status, purge, installer, history
- [x] Feature tests green (regression only this pass)

## Deferred (v0.6+)

- [ ] File-watcher continuous mode (optional; fingerprint skip already ships)
- [ ] Full TUI panes for memory + agent chat
- [ ] crates.io / binary release packaging
- [ ] Perfect rust-analyzer-level resolution

## Run log

| Date | Action | Result |
|------|--------|--------|
| 2026-07-13 | Tier-1/2: incremental index, resolve, export, offline ask, MCP, project memory | ✅ |
| 2026-07-13 | `cargo test --workspace` + clippy `-D warnings` + CLI smokes | ✅ |
