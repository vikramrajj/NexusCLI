# Nexus CLI

**AI-native terminal workspace for code exploration, indexing, and assistance — plus Burrow, a Linux system cleaner.**

[![CI](https://github.com/vikramrajj/NexusCLI/actions/workflows/ci.yml/badge.svg)](https://github.com/vikramrajj/NexusCLI/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-see%20crates-blue.svg)](#license)
[![Rust](https://img.shields.io/badge/rust-edition%202021-orange.svg)](https://www.rust-lang.org/)

Nexus is a single-binary Rust toolkit that combines **file browsing**, **AST code intelligence**, **frecency ranking**, **cross-session memory**, and an optional **LLM agent** that queries your local code graph instead of grepping blindly.

This repository also ships **[Burrow](burrow/README.md)** — a Mole-inspired Linux cleaner for caches, disk analysis, and build-artifact cleanup.

---

## Why Nexus?

Most coding agents burn tokens on discovery (`grep` / `glob` / `read`) before they can reason about your code. Standalone code-graph tools index well but sit outside your daily terminal workflow. File managers browse files but know nothing about symbols.

**Nexus bridges those worlds:**

| Capability | What you get |
|------------|----------------|
| **File Lens** | Dual-pane TUI explorer, gitignore-aware walker, quick-look preview |
| **SmartRank** | Hot files float to the top based on how often/recently you open them |
| **Code Lens** | tree-sitter index (Rust, TypeScript/JS, Python, Go) stored in SQLite + FTS5 |
| **Memory Lens** | User-seeded facts, decisions, gotchas — searchable across sessions |
| **Agent** | OpenAI-compatible chat that uses local tools: graph search, impact, file read, memory |

```
Source files ──► tree-sitter parsers ──► Symbol graph ──► SQLite + FTS5
                                                         │
                         TUI ◄── query (search/callers/impact)
                         CLI ◄── nexus graph / nexus ask
                         Agent tools ◄── fewer blind greps
```

---

## Repository layout

```
NexusCLI/
├── nexus-core/     # Library: walker, ranking, codegen, memory, agent, TUI
├── nexus/          # `nexus` binary
├── burrow/         # `burrow` binary (Linux cleaner)
├── docs/           # Design notes, state, analysis
└── .github/        # CI
```

---

## Install

**Requirements:** Rust stable (1.75+ recommended), Linux or macOS for full TUI support.

```bash
git clone https://github.com/vikramrajj/NexusCLI.git
cd NexusCLI

# Build everything
cargo build --release

# Binaries
./target/release/nexus --help
./target/release/burrow --help

# Optional: install to ~/.cargo/bin
cargo install --path nexus
cargo install --path burrow
```

---

## Nexus — quick start

### Interactive TUI

```bash
nexus                 # dual-pane file explorer (default)
nexus explore
```

| Key | Action |
|-----|--------|
| `j` / `k` or arrows | Move selection |
| `h` / `l` or Enter | Parent / enter directory |
| Space | Quick-look preview |
| `/` | Filter files by name |
| Tab | Switch to **Code Graph** pane |
| `r` (in code graph) | Re-index project |
| `q` | Quit (saves frecency scores) |

### Code graph

```bash
# Index the current project (writes .nexus/codegraph.db)
nexus index -d .

# Search symbols (FTS5)
nexus graph search FileWalker -d .

# Call graph
nexus graph callers search -d .
nexus graph callees walk -d .

# Impact analysis (who would break if this changes?)
nexus graph impact walk --depth 3 -d .

# Symbols in one file
nexus graph file src/engine/walker.rs -d .
```

Supported languages today: **Rust**, **TypeScript / JavaScript**, **Python**, **Go**.

### Frecency (hot files)

Navigate files in the TUI; scores persist to `~/.nexus/scores.json`.

```bash
nexus hot -n 10
```

### Memory Lens

```bash
nexus memory add --kind fact --tags auth "JWT uses RS256"
nexus memory add --kind gotcha "sqlite WAL needs fsync on NFS"
nexus memory list
nexus memory search JWT
nexus memory forget m1234567890-1
```

Kinds: `fact` | `decision` | `gotcha` | `pattern` | `note`

### Agent (optional)

Works with any **OpenAI-compatible** HTTP API (OpenAI, Groq, OpenRouter, Ollama with a compatible shim, etc.).

```bash
export NEXUS_API_KEY=sk-...
export NEXUS_BASE_URL=https://api.openai.com/v1   # optional
export NEXUS_MODEL=gpt-4o-mini                    # optional

nexus ask "who calls FileWalker::search?"
nexus ask -d . --verbose "what would break if I rename RankingEngine?"
```

The agent can call local tools:

- `graph_search` / `graph_explore` / `graph_impact`
- `read_file` (project-scoped, 32KB cap)
- `memory_search`

### File search / inspect

```bash
nexus search walker -d .
nexus search walker -d . -a          # include hidden
nexus inspect src/lib.rs
```

### Where data lives

| Path | Purpose |
|------|---------|
| `<project>/.nexus/codegraph.db` | Per-project symbol graph |
| `~/.nexus/scores.json` | Frecency scores |
| `~/.nexus/history.json` | Filter / command history |
| `~/.nexus/memory/entries.json` | Cross-session memory |

---

## Burrow — Linux system cleaner

Mole-inspired maintenance toolkit for Linux. Full docs: **[burrow/README.md](burrow/README.md)**.

```bash
burrow                         # interactive menu
burrow clean --dry-run         # preview cleanup
burrow clean -y                # clean caches (confirm skip with -y)
burrow analyze ~               # disk map TUI
burrow status --json           # health snapshot for scripts
burrow purge --dry-run         # find node_modules, target, venv, etc.
burrow installer               # leftover .deb / AppImage / archives
burrow optimize --dry-run      # cache refresh helpers
burrow history                 # operation log
```

Safety defaults: protected paths (`/etc`, `~/.ssh`, …), dry-run flags, confirmations, whitelist config under `~/.config/burrow/`.

---

## Feature status

| Version | Feature | Status |
|---------|---------|--------|
| v0.1 | File Lens (walker, TUI, search) | Done |
| v0.2 | SmartRank (frecency) | Done |
| v0.3 | Code Lens (multi-lang graph + TUI + CLI) | Done |
| v0.4 | Memory Lens | Done (CLI MVP) |
| v0.5 | Nexus Agent | Done (CLI MVP) |
| — | Burrow cleaner | Done (Linux MVP) |
| v0.6+ | MCP server, incremental reindex, agent/memory TUI panes | Planned |

Progress and design notes live under [`docs/`](docs/).

---

## Develop

```bash
# Tests (unit + integration)
cargo test --workspace

# Lint (CI uses the same gate)
cargo clippy --workspace --all-targets -- -D warnings

# Release build
cargo build --release
```

**Conventions**

- TDD where practical
- Zero `unsafe` in application source
- `thiserror` in libraries, `anyhow` at CLI boundaries
- Language: Rust, edition 2021

---

## Design docs

| Doc | Contents |
|-----|----------|
| [docs/ANALYSIS.md](docs/ANALYSIS.md) | Product analysis, strengths, gaps |
| [docs/IMPLEMENTATION-PLAN.md](docs/IMPLEMENTATION-PLAN.md) | Completion plan / definition of done |
| [docs/CODE-LENS-DESIGN.md](docs/CODE-LENS-DESIGN.md) | AST graph technical design |
| [docs/nexus-holistic-plan.md](docs/nexus-holistic-plan.md) | Five-pillar product vision |
| [docs/STATE.md](docs/STATE.md) | Current implementation state |
| [docs/SKILL.md](docs/SKILL.md) | Contributor / agent conventions |

---

## Roadmap (high level)

1. **MCP server** — expose the code graph to external agents
2. **Incremental indexing** — mtime / watcher-based updates
3. **Richer TUI** — memory browser + agent chat panes
4. **Deeper edge resolution** — reduce name-collision false links
5. **Packaging** — crates.io / binary releases

Contributions and issue reports are welcome. Large AI-only drive-by PRs are discouraged — please understand and own the code you submit.

---

## License

- **Nexus** crates: see individual package metadata (currently unlicensed in-tree; treat as source-available until a LICENSE is added if you redistribute).
- **Burrow**: GPL-3.0-or-later (Mole-inspired).

---

## Acknowledgments

- [tree-sitter](https://tree-sitter.github.io/tree-sitter/) language parsers
- [ratatui](https://ratatui.rs/) TUI framework
- [Mole](https://github.com/tw93/mole) for Burrow’s product inspiration
- Code-graph research showing large token/tool-call savings when agents query structure instead of scanning files
