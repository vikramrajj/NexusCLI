# Code Lens — Technical Design

## Overview

Code Lens is Nexus's AST-powered code intelligence engine. It uses tree-sitter to parse source files into a symbol graph (functions, classes, methods, calls, imports) stored in SQLite with FTS5. AI agents query the graph instead of grepping/reading files — reducing tool calls by ~58% and token usage by ~47%.

## Architecture

```
Source Files (.rs, .ts, .py, .go, ...)
        │
        ▼
┌───────────────────┐
│  Tree-Sitter      │  ← tree-sitter + language grammars
│  Parsers          │
└───────┬───────────┘
        │ AST nodes
        ▼
┌───────────────────┐
│  Symbol Extractor │  ← language-specific queries extract:
│  (per-language)   │    functions, classes, methods, structs,
│                   │    interfaces, imports, calls, inheritance
└───────┬───────────┘
        │ SymbolGraph { nodes: Vec<Symbol>, edges: Vec<Edge> }
        ▼
┌───────────────────┐
│  Edge Resolver    │  ← cross-file reference resolution:
│                   │    import → definition, call → callee
└───────┬───────────┘
        │ Resolved Symbol Graph
        ▼
┌───────────────────┐
│  SQLite + FTS5    │  ← persistent storage
│  (.codegraph.db)  │    nodes table, edges table, fts5 index
└───────┬───────────┘
        │
        ▼
┌───────────────────┐      ┌──────────────────┐
│  Query Engine     │ ───▶ │  TUI Pane        │
│  search, callers, │      │  Symbol tree     │
│  callees, impact  │      │  Call graphs     │
└───────────────────┘      │  Search results  │
                           └──────────────────┘
```

## Data Model

### Symbol (a node in the graph)

```rust
pub struct Symbol {
    pub id: u64,              // auto-increment primary key
    pub name: String,          // function/class/method name
    pub kind: SymbolKind,      // Function, Class, Method, Struct, Interface, etc.
    pub file_path: PathBuf,    // relative to project root
    pub line_start: usize,
    pub line_end: usize,
    pub col_start: usize,
    pub col_end: usize,
    pub visibility: Visibility, // Public, Private, Protected, Default
    pub parent_id: Option<u64>, // for methods → their class
    pub signature: String,      // "fn foo(bar: &str) -> Result<()>"
    pub language: Language,
}

pub enum SymbolKind {
    Function,
    Method,
    Class,
    Struct,
    Interface,
    Trait,
    Enum,
    TypeAlias,
    Constant,
    Variable,
    Module,
    Component,  // React/Vue components
}

pub enum Visibility {
    Public,
    Private,
    Protected,
    Default,
}

pub enum Language {
    Rust,
    TypeScript,
    JavaScript,
    Python,
    Go,
    // extensible
}
```

### Edge (a relationship between symbols)

```rust
pub struct Edge {
    pub id: u64,
    pub source_id: u64,       // caller / importer / child
    pub target_id: u64,       // callee / imported / parent
    pub kind: EdgeKind,
    pub file_path: Option<PathBuf>, // cross-file edge reference
}

pub enum EdgeKind {
    Calls,          // function A calls function B
    Imports,        // file A imports symbol B
    Extends,        // class A extends/derives from class B
    Implements,     // class A implements interface B
    Defines,        // class A defines method B (parent-child)
    References,     // variable A references type B
    FrameworkRoute, // URL pattern → handler (Django, Express, etc.)
}
```

## SQLite Schema

```sql
CREATE TABLE symbols (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    file_path TEXT NOT NULL,
    line_start INTEGER NOT NULL,
    line_end INTEGER NOT NULL,
    col_start INTEGER NOT NULL,
    col_end INTEGER NOT NULL,
    visibility TEXT NOT NULL DEFAULT 'default',
    parent_id INTEGER,
    signature TEXT NOT NULL DEFAULT '',
    language TEXT NOT NULL,
    source TEXT NOT NULL DEFAULT '' -- verbatim source snippet
);

CREATE TABLE edges (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source_id INTEGER NOT NULL,
    target_id INTEGER NOT NULL,
    kind TEXT NOT NULL,
    file_path TEXT,
    FOREIGN KEY(source_id) REFERENCES symbols(id),
    FOREIGN KEY(target_id) REFERENCES symbols(id)
);

CREATE VIRTUAL TABLE symbols_fts USING fts5(
    name, signature, source,
    content='symbols',
    content_rowid='id'
);

CREATE INDEX idx_symbols_file ON symbols(file_path);
CREATE INDEX idx_symbols_kind ON symbols(kind);
CREATE INDEX idx_symbols_name ON symbols(name);
CREATE INDEX idx_edges_source ON edges(source_id);
CREATE INDEX idx_edges_target ON edges(target_id);
CREATE INDEX idx_edges_kind ON edges(kind);
```

## Query API

```rust
pub trait CodeGraphQuery {
    /// Full-text search across symbol names, signatures, and sources
    fn search(&self, query: &str, limit: usize) -> Result<Vec<Symbol>>;

    /// Find all callers of a symbol
    fn callers(&self, symbol_id: u64, limit: usize) -> Result<Vec<(Symbol, Edge)>>;

    /// Find all callees of a symbol
    fn callees(&self, symbol_id: u64, limit: usize) -> Result<Vec<(Symbol, Edge)>>;

    /// Impact radius: all symbols transitively affected by changing this symbol
    fn impact(&self, symbol_id: u64, depth: usize) -> Result<Vec<(Symbol, u32)>>;

    /// Get a specific symbol by ID with its full source
    fn node(&self, symbol_id: u64) -> Result<Symbol>;

    /// Get symbols grouped by file
    fn file_symbols(&self, file_path: &Path) -> Result<Vec<Symbol>>;

    /// Explode: comprehensive context — the symbol, its callers, callees,
    /// related symbols, and their source — all in one query
    fn explore(&self, query: &str) -> Result<ExploreResult>;
}
```

## Language Support — Phase 1

| Language | Extensions | Priority |
|----------|-----------|----------|
| Rust | `.rs` | P0 — Nexus is Rust, self-dogfood |
| TypeScript/TSX | `.ts`, `.tsx` | P0 — largest user base |
| JavaScript | `.js`, `.jsx`, `.mjs` | P0 — universal |
| Python | `.py` | P1 — dominant language |
| Go | `.go` | P1 — common in CLI tools |

## Tree-Sitter Query Strategy

For each language, we write tree-sitter queries that capture:

### Rust
```scheme
; Function definitions
(function_item
  name: (identifier) @name
  parameters: (parameters) @params
  return_type: (return_type)? @return
  body: (block) @body) @fn

; Struct definitions
(struct_item
  name: (type_identifier) @name
  fields: (field_declaration_list) @fields) @struct

; Impl blocks
(impl_item
  trait: (type_identifier)? @trait
  type: (type_identifier) @type
  body: (declaration_list) @methods) @impl

; Call expressions
(call_expression
  function: (identifier) @caller
  arguments: (arguments) @args) @call

; Use imports
(use_declaration
  argument: (scoped_identifier) @import) @use
```

### TypeScript
```scheme
; Function declarations
(function_declaration
  name: (identifier) @name
  parameters: (formal_parameters) @params
  return_type: (type_annotation)? @return) @fn

; Class declarations
(class_declaration
  name: (type_identifier) @name
  heritage_clause: (extends_clause)? @extends
  body: (class_body) @body) @class
```

### Python
```scheme
; Function definitions
(function_definition
  name: (identifier) @name
  parameters: (parameters) @params
  return_type: (type)? @return) @fn

; Class definitions
(class_definition
  name: (identifier) @name
  superclasses: (argument_list)? @bases) @class
```

### Go
```scheme
; Function declarations
(function_declaration
  name: (identifier) @name
  parameters: (parameter_list) @params
  result: (parameter_list)? @return) @fn
```

## File Layout (v0.3)

```
nexus-core/src/codegen/
├── mod.rs               // re-exports, public API
├── parser.rs            // tree-sitter orchestration, language detection
├── extractor.rs         // Symbol extraction from AST
├── resolver.rs          // Cross-file edge resolution
├── graph.rs             // SymbolGraph data structure
├── store.rs             // SQLite + FTS5 persistence
├── query.rs             // Query engine (search, callers, callees, impact)
├── indexer.rs           // Full-project indexing orchestrator
├── watcher.rs           // File watcher for auto-sync (inotify)
└── languages/
    ├── mod.rs           // Language detector + registry trait
    ├── rust.rs          // Rust tree-sitter queries
    ├── typescript.rs    // TypeScript/TSX queries
    ├── python.rs        // Python queries
    └── go.rs            // Go queries
```

## Dependencies to Add

```toml
# nexus-core/Cargo.toml additions
tree-sitter = "0.24"
tree-sitter-rust = "0.23"
tree-sitter-typescript = "0.23"
tree-sitter-python = "0.23"
tree-sitter-go = "0.23"
rusqlite = { version = "0.31", features = ["bundled"] }  # bundled SQLite with FTS5
notify = "6"         # file watcher for auto-sync
walkdir = "2"        # non-async file discovery for indexing
```

## Performance Targets

| Metric | Target |
|--------|--------|
| Index nexus-core (~25 .rs files) | < 1s |
| Index ripgrep (~200 .rs files) | < 3s |
| Index tokio (~800 .rs files) | < 5s |
| FTS5 search (any query) | < 50ms |
| Impact analysis (depth 5) | < 200ms |
| SQLite DB size (per 1000 files) | < 5MB |
| Memory during indexing (10K files) | < 100MB |

## Testing Strategy

### Unit Tests (with tempfile fixtures)
- Parse a single file → correct symbols extracted
- Parse a file with errors → graceful partial results
- Edge resolution: import → definition
- FTS5 search: find by name, find by signature
- Callers/callees: correct results for known call graph

### Integration Tests
- Index nexus-core itself → query `FileWalker`, verify callers include `App`
- Index ripgrep → query `search`, verify callers
- Cross-language: index a mixed TS/Python project

### Edge Cases
- Circular imports (A imports B, B imports A)
- Dynamic dispatch / reflection (not resolved — documented limitation)
- Binary files (skipped gracefully)
- Very large files (>1MB — skipped)
- Files with no parseable symbols (empty, comments only)
