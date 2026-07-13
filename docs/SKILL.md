# Nexus Project Skill

## Project Identity
- **Name:** Nexus CLI
- **Language:** Rust (stable, edition 2021)
- **Structure:** Workspace (nexus-core library + nexus binary)
- **Repo:** github.com/vikramrajj/NexusCLI

## Development Conventions
- **TDD:** Red (test) → Green (minimal code) → Refactor (clippy clean)
- **No unsafe:** Zero unsafe blocks across the entire codebase
- **Error handling:** `thiserror` for library errors, `anyhow` for CLI
- **Async:** `tokio` runtime, recursive async functions use `Box::pin`
- **Testing:** Integration tests in `nexus-core/tests/`, unit tests in `#[cfg(test)]` modules
- **Clippy:** `cargo clippy --workspace -- -D warnings` must pass before any commit
- **Commit format:** Conventional commits, must include `Co-authored-by: CommandCodeBot <noreply@commandcode.ai>`

## Architecture Decisions
1. **Workspace over single crate** — separates library logic (nexus-core) from CLI entry (nexus)
2. **File walker is sequential** — parallel spawn via `tokio::spawn` is done at TUI level (entire walk as background task), not inside the walker
3. **Gitignore via `globset`** — standard crate, same approach as `fd` and `ripgrep`
4. **SQLite for code graph** — not Neo4j/KuzuDB. Keeps Nexus self-contained, zero external deps. FTS5 for full-text symbol search
5. **JSON for config/persistence** — human-readable, debuggable, no schema migration needed
6. **Derive `Default` for state structs** — clippy rule, cleaner than manual impls
7. **Recursive async uses `Box::pin` + `Send` bound** — Rust compiler requirement

## Module Map
```
nexus-core/src/
├── lib.rs              → pub mod engine, error, suggest, ui, codegen, memory, agent, paths
├── error.rs            → NexusError enum (thiserror)
├── paths.rs            → nexus_home, codegraph_db_path, scores/history/memory paths
├── engine/
│   ├── walker.rs       → FileWalker, FileEntry, WalkConfig
│   ├── gitignore.rs    → GitIgnoreFilter (globset-based)
│   └── ranking.rs      → RankingEngine, ScoreEntry (frecency)
├── suggest/            → completer, hinter, PersistentHistory
├── ui/                 → App, file_tree, preview, code_graph
├── codegen/            → parsers, indexer, store, query
├── memory/             → MemoryStore, search
└── agent/              → ChatProvider, tools, AgentSession
```

## Key Types
```rust
// error.rs
pub enum NexusError { Io, PermissionDenied, IndexOverflow, History, Terminal, Walk }

// engine/walker.rs
pub struct FileWalker { root, config, gitignore_filter }
pub struct FileEntry { relative_path, absolute_path, metadata, depth }
pub struct FileMetadata { mode, size, modified, is_dir, is_symlink }
pub struct WalkConfig { max_depth, follow_symlinks, include_hidden, respect_gitignore }

// engine/ranking.rs [v0.2]
pub struct RankingEngine { scores: HashMap<PathBuf, ScoreEntry>, max_entries }
pub struct ScoreEntry { path, frequency, last_accessed, score }

// suggest/completer.rs
pub struct NexusCompleter { terms, root, gitignore }

// suggest/hinter.rs
pub struct NexusHinter { history }

// suggest/history.rs
pub struct PersistentHistory { path, entries: VecDeque<String>, max_entries, dirty }
```

## Verification Command Sequence
```bash
cargo test --workspace                          # All tests
cargo clippy --workspace -- -D warnings         # Lint
grep -r "unsafe" nexus-core/src/ nexus/src/    # Safety check (must be empty)
cargo build --release                           # Release build
```

## State File
Development progress is tracked in `docs/STATE.md`. Update it after each feature completion.
