# Nexus CLI — Holistic Product Plan (v2)

## Code Graph Research Summary

### What CodeGraph (47K ★) & CodeGraphContext (3.7K ★) Prove

Every AI coding agent wastes ~20 tool calls and thousands of tokens on **discovery** — grep, glob, read — just to find files and understand structure. CodeGraph pre-builds that map using tree-sitter AST parsing into a knowledge graph (symbols, edges, calls, imports, classes). AI agents query it directly instead of scanning. Benchmarked: **58% fewer tool calls, 47% fewer tokens, 22% faster** across VS Code, Django, Tokio, etc.

**What they DON'T do:** integrate with file exploration, frecency ranking, cross-session memory, or a TUI. They're standalone MCP servers you bolt onto an external agent.

### Nexus's Unique Position

| Capability | CodeGraph | CodeGraphContext | Claude Code | Codex CLI | Yazi/lf | **Nexus** |
|-----------|-----------|-----------------|-------------|-----------|---------|-----------|
| Code Graph (AST index) | ✅ tree-sitter | ✅ tree-sitter | ❌ grep/read | ❌ grep/read | ❌ | ✅ tree-sitter (Rust native) |
| File Tree Browsing | ❌ | ❌ | ❌ | ❌ | ✅ | ✅ |
| Frecency Ranking | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ |
| Cross-Session Memory | ❌ | ❌ | ❌ 3rd-party | ⚠️ auto-only | ❌ | ✅ user-seeded |
| Dual-Pane TUI | ❌ | ❌ | ❌ | ❌ | ✅ | ✅ |
| Quick-Look Preview | ❌ | ❌ | ❌ | ❌ | ⚠️ Yazi | ✅ |
| Provider-Agnostic Agent | ❌ | ❌ | ❌ Anthropic | ❌ OpenAI | ❌ | ✅ |
| Native (no npm/Python) | ❌ TS | ❌ Python | ❌ TS | Rust ✅ | Mixed | Rust ✅ |
| MCP Server | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ (v0.5) |
| Single Binary | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ |
| All-in-One Workspace | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ |

---

## The Five Pillars of Nexus

### Pillar 0: Code Lens — AST-Powered Code Intelligence (Foundation)

**What:** Tree-sitter parses source into a knowledge graph. Symbols, edges, call graphs, imports — indexed in SQLite with FTS5. The AI agent queries the graph instead of scanning files.

**Why it's Pillar 0:** Without this, the AI agent is blind. Every session starts with grep/glob/read discovery — burning tokens on structure-finding instead of problem-solving. Code Lens makes the agent *see* the codebase instantly.

**Why native, not a bolt-on:** CodeGraph is an MCP server you install separately. Nexus builds it in. One binary. Zero configuration. The code graph feeds SmartRank (what you open most), Memory Lens (what you learned), and the Agent (what to understand).

### Pillar 1: File Lens — Intelligent File Explorer (Built)

**What:** Recursive async file walker, .gitignore filtering, dual-pane TUI, quick-look preview.

### Pillar 2: SmartRank — Frecency File Intelligence

**What:** Learns which files you open/edit most. Hot files float to the top. Search ranks by your patterns. Compounds over time.

### Pillar 3: Memory Lens — Cross-Session Intelligence

**What:** User-seeded + auto-enriched + editable + searchable memory. `/remember`, `/forget`, auto-injection into LLM context. Outlasts every session.

### Pillar 4: Nexus Agent — Provider-Agnostic AI Assistant

**What:** `/ask`, `/review`, `/fix`, `/search`. Works with any LLM provider. Lives in the TUI pane. Respects your code graph and memory.

---

## Why Nexus Wins

No tool bridges these five capabilities. The market is split into:
1. File managers (ranger/lf/Yazi) — great browsing, zero AI, zero memory
2. Coding agents (Claude Code/Codex/OpenCode) — great editing, broken memory, no file management
3. Code graph tools (CodeGraph/CGC) — great indexing, standalone, no UI

**Nexus is the only tool that says:** *"I should index your code, remember what you care about, surface it intelligently, and help you understand it — regardless of which LLM you prefer — all in one terminal window."*
