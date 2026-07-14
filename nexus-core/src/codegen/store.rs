use std::path::{Path, PathBuf};

use rusqlite::{params, Connection};

use crate::codegen::graph::{Edge, EdgeKind, Language, Symbol, SymbolKind, Visibility};
use crate::error::NexusError;

pub type Result<T> = std::result::Result<T, NexusError>;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS symbols (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    file_path TEXT NOT NULL,
    line_start INTEGER NOT NULL,
    line_end INTEGER NOT NULL,
    col_start INTEGER NOT NULL,
    col_end INTEGER NOT NULL,
    visibility TEXT NOT NULL,
    parent_name TEXT,
    signature TEXT NOT NULL DEFAULT '',
    language TEXT NOT NULL,
    source TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS edges (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source_id INTEGER NOT NULL,
    target_id INTEGER NOT NULL,
    source_name TEXT NOT NULL,
    target_name TEXT NOT NULL,
    kind TEXT NOT NULL,
    file_path TEXT,
    FOREIGN KEY (source_id) REFERENCES symbols(id) ON DELETE CASCADE,
    FOREIGN KEY (target_id) REFERENCES symbols(id) ON DELETE CASCADE
);

CREATE VIRTUAL TABLE IF NOT EXISTS symbols_fts USING fts5(
    name,
    file_path,
    signature,
    source,
    content='symbols',
    content_rowid='id'
);

CREATE TRIGGER IF NOT EXISTS symbols_ai AFTER INSERT ON symbols BEGIN
    INSERT INTO symbols_fts(rowid, name, file_path, signature, source)
    VALUES (new.id, new.name, new.file_path, new.signature, new.source);
END;

CREATE TRIGGER IF NOT EXISTS symbols_ad AFTER DELETE ON symbols BEGIN
    INSERT INTO symbols_fts(symbols_fts, rowid, name, file_path, signature, source)
    VALUES ('delete', old.id, old.name, old.file_path, old.signature, old.source);
END;

CREATE TRIGGER IF NOT EXISTS symbols_au AFTER UPDATE ON symbols BEGIN
    INSERT INTO symbols_fts(symbols_fts, rowid, name, file_path, signature, source)
    VALUES ('delete', old.id, old.name, old.file_path, old.signature, old.source);
    INSERT INTO symbols_fts(rowid, name, file_path, signature, source)
    VALUES (new.id, new.name, new.file_path, new.signature, new.source);
END;

CREATE INDEX IF NOT EXISTS idx_symbols_file ON symbols(file_path);
CREATE INDEX IF NOT EXISTS idx_symbols_kind ON symbols(kind);
CREATE INDEX IF NOT EXISTS idx_symbols_name ON symbols(name);
CREATE INDEX IF NOT EXISTS idx_edges_source ON edges(source_id);
CREATE INDEX IF NOT EXISTS idx_edges_target ON edges(target_id);
CREATE INDEX IF NOT EXISTS idx_edges_kind ON edges(kind);

CREATE TABLE IF NOT EXISTS file_fingerprints (
    file_path TEXT PRIMARY KEY,
    fingerprint TEXT NOT NULL,
    mtime_secs INTEGER NOT NULL DEFAULT 0,
    size INTEGER NOT NULL DEFAULT 0
);
";

pub struct CodeStore {
    conn: Connection,
}

impl CodeStore {
    /// Open (or create) a SQLite database at the given path and run migrations.
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)
            .map_err(|e| NexusError::CodeGraph(format!("open db: {}", e)))?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")
            .map_err(|e| NexusError::CodeGraph(format!("set pragmas: {}", e)))?;
        conn.execute_batch(SCHEMA)
            .map_err(|e| NexusError::CodeGraph(format!("run schema: {}", e)))?;
        Ok(Self { conn })
    }

    /// Delete all symbols, edges, and fingerprints from the database.
    pub fn clear(&self) -> Result<()> {
        self.conn
            .execute_batch(
                "DELETE FROM edges; DELETE FROM symbols; DELETE FROM symbols_fts; DELETE FROM file_fingerprints;",
            )
            .map_err(|e| NexusError::CodeGraph(format!("clear: {}", e)))?;
        Ok(())
    }

    /// Load all file fingerprints as path -> fingerprint string.
    pub fn load_fingerprints(&self) -> Result<std::collections::HashMap<String, String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT file_path, fingerprint FROM file_fingerprints")
            .map_err(|e| NexusError::CodeGraph(format!("prepare fingerprints: {}", e)))?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|e| NexusError::CodeGraph(format!("query fingerprints: {}", e)))?;
        let mut map = std::collections::HashMap::new();
        for row in rows {
            let (path, fp) = row.map_err(|e| NexusError::CodeGraph(format!("row: {}", e)))?;
            map.insert(path, fp);
        }
        Ok(map)
    }

    /// Replace the entire fingerprint set (used after a full index).
    pub fn replace_fingerprints(
        &self,
        fingerprints: &[(String, String, i64, i64)],
    ) -> Result<()> {
        self.conn
            .execute_batch("DELETE FROM file_fingerprints;")
            .map_err(|e| NexusError::CodeGraph(format!("clear fingerprints: {}", e)))?;
        let mut stmt = self
            .conn
            .prepare(
                "INSERT INTO file_fingerprints (file_path, fingerprint, mtime_secs, size)
                 VALUES (?1, ?2, ?3, ?4)",
            )
            .map_err(|e| NexusError::CodeGraph(format!("prepare insert fp: {}", e)))?;
        for (path, fp, mtime, size) in fingerprints {
            stmt.execute(params![path, fp, mtime, size])
                .map_err(|e| NexusError::CodeGraph(format!("insert fp: {}", e)))?;
        }
        Ok(())
    }

    /// Delete all edges only (symbols kept) — used during partial rebuilds.
    pub fn clear_edges(&self) -> Result<()> {
        self.conn
            .execute_batch("DELETE FROM edges;")
            .map_err(|e| NexusError::CodeGraph(format!("clear edges: {}", e)))?;
        Ok(())
    }

    /// Delete symbols (and cascading edges) for one relative file path.
    pub fn delete_symbols_for_file(&self, file_path: &Path) -> Result<()> {
        self.conn
            .execute(
                "DELETE FROM symbols WHERE file_path = ?1",
                params![file_path.to_string_lossy()],
            )
            .map_err(|e| NexusError::CodeGraph(format!("delete symbols by file: {}", e)))?;
        Ok(())
    }

    /// Insert symbols and return their assigned IDs.
    pub fn insert_symbols(&self, symbols: &[Symbol]) -> Result<Vec<u64>> {
        let mut ids = Vec::with_capacity(symbols.len());
        let mut stmt = self
            .conn
            .prepare(
                "INSERT INTO symbols (name, kind, file_path, line_start, line_end, col_start, col_end, visibility, parent_name, signature, language, source)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            )
            .map_err(|e| NexusError::CodeGraph(format!("prepare insert symbols: {}", e)))?;

        for sym in symbols {
            stmt.execute(params![
                sym.name,
                kind_to_str(&sym.kind),
                sym.file_path.to_string_lossy(),
                sym.line_start as i64,
                sym.line_end as i64,
                sym.col_start as i64,
                sym.col_end as i64,
                visibility_to_str(&sym.visibility),
                sym.parent_name,
                sym.signature,
                language_to_str(&sym.language),
                sym.source,
            ])
            .map_err(|e| NexusError::CodeGraph(format!("insert symbol: {}", e)))?;
            ids.push(self.conn.last_insert_rowid() as u64);
        }
        Ok(ids)
    }

    /// Load all symbols from the database.
    pub fn load_symbols(&self) -> Result<Vec<Symbol>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, name, kind, file_path, line_start, line_end, col_start, col_end, visibility, parent_name, signature, language, source
                 FROM symbols ORDER BY id",
            )
            .map_err(|e| NexusError::CodeGraph(format!("prepare load symbols: {}", e)))?;

        let rows = stmt
            .query_map([], |row| {
                Ok(Symbol {
                    id: Some(row.get::<_, i64>(0)? as u64),
                    name: row.get(1)?,
                    kind: str_to_kind(&row.get::<_, String>(2)?),
                    file_path: PathBuf::from(row.get::<_, String>(3)?),
                    line_start: row.get::<_, i64>(4)? as usize,
                    line_end: row.get::<_, i64>(5)? as usize,
                    col_start: row.get::<_, i64>(6)? as usize,
                    col_end: row.get::<_, i64>(7)? as usize,
                    visibility: str_to_visibility(&row.get::<_, String>(8)?),
                    parent_name: row.get(9)?,
                    signature: row.get(10)?,
                    language: str_to_language(&row.get::<_, String>(11)?),
                    source: row.get(12)?,
                })
            })
            .map_err(|e| NexusError::CodeGraph(format!("query symbols: {}", e)))?;

        let mut symbols = Vec::new();
        for row in rows {
            symbols.push(row.map_err(|e| NexusError::CodeGraph(format!("row: {}", e)))?);
        }
        Ok(symbols)
    }

    /// Insert edges and return their assigned IDs.
    pub fn insert_edges(&self, edges: &[Edge]) -> Result<Vec<u64>> {
        let mut ids = Vec::with_capacity(edges.len());
        let mut stmt = self
            .conn
            .prepare(
                "INSERT INTO edges (source_id, target_id, source_name, target_name, kind, file_path)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )
            .map_err(|e| NexusError::CodeGraph(format!("prepare insert edges: {}", e)))?;

        for edge in edges {
            let source_id = edge.source_id.unwrap_or(0) as i64;
            let target_id = edge.target_id.unwrap_or(0) as i64;
            stmt.execute(params![
                source_id,
                target_id,
                edge.source_name,
                edge.target_name,
                edge_kind_to_str(&edge.kind),
                edge.file_path.as_ref().map(|p| p.to_string_lossy().to_string()),
            ])
            .map_err(|e| NexusError::CodeGraph(format!("insert edge: {}", e)))?;
            ids.push(self.conn.last_insert_rowid() as u64);
        }
        Ok(ids)
    }

    /// Load all edges from the database.
    pub fn load_edges(&self) -> Result<Vec<Edge>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, source_id, target_id, source_name, target_name, kind, file_path
                 FROM edges ORDER BY id",
            )
            .map_err(|e| NexusError::CodeGraph(format!("prepare load edges: {}", e)))?;

        let rows = stmt
            .query_map([], |row| {
                Ok(Edge {
                    id: Some(row.get::<_, i64>(0)? as u64),
                    source_id: Some(row.get::<_, i64>(1)? as u64),
                    target_id: Some(row.get::<_, i64>(2)? as u64),
                    source_name: row.get(3)?,
                    target_name: row.get(4)?,
                    kind: str_to_edge_kind(&row.get::<_, String>(5)?),
                    file_path: row.get::<_, Option<String>>(6)?.map(PathBuf::from),
                })
            })
            .map_err(|e| NexusError::CodeGraph(format!("query edges: {}", e)))?;

        let mut edges = Vec::new();
        for row in rows {
            edges.push(row.map_err(|e| NexusError::CodeGraph(format!("row: {}", e)))?);
        }
        Ok(edges)
    }

    /// Full-text search on symbols using FTS5.
    pub fn search(&self, query: &str) -> Result<Vec<Symbol>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT s.id, s.name, s.kind, s.file_path, s.line_start, s.line_end, s.col_start, s.col_end,
                        s.visibility, s.parent_name, s.signature, s.language, s.source
                 FROM symbols_fts fts
                 JOIN symbols s ON s.id = fts.rowid
                 WHERE symbols_fts MATCH ?1
                 ORDER BY rank",
            )
            .map_err(|e| NexusError::CodeGraph(format!("prepare fts search: {}", e)))?;

        let rows = stmt
            .query_map(params![query], |row| {
                Ok(Symbol {
                    id: Some(row.get::<_, i64>(0)? as u64),
                    name: row.get(1)?,
                    kind: str_to_kind(&row.get::<_, String>(2)?),
                    file_path: PathBuf::from(row.get::<_, String>(3)?),
                    line_start: row.get::<_, i64>(4)? as usize,
                    line_end: row.get::<_, i64>(5)? as usize,
                    col_start: row.get::<_, i64>(6)? as usize,
                    col_end: row.get::<_, i64>(7)? as usize,
                    visibility: str_to_visibility(&row.get::<_, String>(8)?),
                    parent_name: row.get(9)?,
                    signature: row.get(10)?,
                    language: str_to_language(&row.get::<_, String>(11)?),
                    source: row.get(12)?,
                })
            })
            .map_err(|e| NexusError::CodeGraph(format!("query fts: {}", e)))?;

        let mut symbols = Vec::new();
        for row in rows {
            symbols.push(row.map_err(|e| NexusError::CodeGraph(format!("row: {}", e)))?);
        }
        Ok(symbols)
    }

    /// Filter symbols by kind.
    pub fn search_by_kind(&self, kind: SymbolKind) -> Result<Vec<Symbol>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, name, kind, file_path, line_start, line_end, col_start, col_end, visibility, parent_name, signature, language, source
                 FROM symbols WHERE kind = ?1 ORDER BY name",
            )
            .map_err(|e| NexusError::CodeGraph(format!("prepare kind search: {}", e)))?;

        let kind_str = kind_to_str(&kind);
        let rows = stmt
            .query_map(params![kind_str], |row| {
                Ok(Symbol {
                    id: Some(row.get::<_, i64>(0)? as u64),
                    name: row.get(1)?,
                    kind: str_to_kind(&row.get::<_, String>(2)?),
                    file_path: PathBuf::from(row.get::<_, String>(3)?),
                    line_start: row.get::<_, i64>(4)? as usize,
                    line_end: row.get::<_, i64>(5)? as usize,
                    col_start: row.get::<_, i64>(6)? as usize,
                    col_end: row.get::<_, i64>(7)? as usize,
                    visibility: str_to_visibility(&row.get::<_, String>(8)?),
                    parent_name: row.get(9)?,
                    signature: row.get(10)?,
                    language: str_to_language(&row.get::<_, String>(11)?),
                    source: row.get(12)?,
                })
            })
            .map_err(|e| NexusError::CodeGraph(format!("query kind: {}", e)))?;

        let mut symbols = Vec::new();
        for row in rows {
            symbols.push(row.map_err(|e| NexusError::CodeGraph(format!("row: {}", e)))?);
        }
        Ok(symbols)
    }

    /// Find all callers (edges where target_id = symbol_id) and their source symbols.
    pub fn callers(&self, symbol_id: u64) -> Result<Vec<(Edge, Symbol)>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT e.id, e.source_id, e.target_id, e.source_name, e.target_name, e.kind, e.file_path,
                        s.id, s.name, s.kind, s.file_path, s.line_start, s.line_end, s.col_start, s.col_end,
                        s.visibility, s.parent_name, s.signature, s.language, s.source
                 FROM edges e
                 JOIN symbols s ON s.id = e.source_id
                 WHERE e.target_id = ?1 AND e.kind = 'calls'
                 ORDER BY e.id",
            )
            .map_err(|e| NexusError::CodeGraph(format!("prepare callers: {}", e)))?;

        let rows = stmt
            .query_map(params![symbol_id as i64], |row| {
                let edge = Edge {
                    id: Some(row.get::<_, i64>(0)? as u64),
                    source_id: Some(row.get::<_, i64>(1)? as u64),
                    target_id: Some(row.get::<_, i64>(2)? as u64),
                    source_name: row.get(3)?,
                    target_name: row.get(4)?,
                    kind: str_to_edge_kind(&row.get::<_, String>(5)?),
                    file_path: row.get::<_, Option<String>>(6)?.map(PathBuf::from),
                };
                let symbol = Symbol {
                    id: Some(row.get::<_, i64>(7)? as u64),
                    name: row.get(8)?,
                    kind: str_to_kind(&row.get::<_, String>(9)?),
                    file_path: PathBuf::from(row.get::<_, String>(10)?),
                    line_start: row.get::<_, i64>(11)? as usize,
                    line_end: row.get::<_, i64>(12)? as usize,
                    col_start: row.get::<_, i64>(13)? as usize,
                    col_end: row.get::<_, i64>(14)? as usize,
                    visibility: str_to_visibility(&row.get::<_, String>(15)?),
                    parent_name: row.get(16)?,
                    signature: row.get(17)?,
                    language: str_to_language(&row.get::<_, String>(18)?),
                    source: row.get(19)?,
                };
                Ok((edge, symbol))
            })
            .map_err(|e| NexusError::CodeGraph(format!("query callers: {}", e)))?;

        let mut results = Vec::new();
        for row in rows {
            results.push(row.map_err(|e| NexusError::CodeGraph(format!("row: {}", e)))?);
        }
        Ok(results)
    }

    /// Find all callees (edges where source_id = symbol_id) and their target symbols.
    pub fn callees(&self, symbol_id: u64) -> Result<Vec<(Edge, Symbol)>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT e.id, e.source_id, e.target_id, e.source_name, e.target_name, e.kind, e.file_path,
                        s.id, s.name, s.kind, s.file_path, s.line_start, s.line_end, s.col_start, s.col_end,
                        s.visibility, s.parent_name, s.signature, s.language, s.source
                 FROM edges e
                 JOIN symbols s ON s.id = e.target_id
                 WHERE e.source_id = ?1 AND e.kind = 'calls'
                 ORDER BY e.id",
            )
            .map_err(|e| NexusError::CodeGraph(format!("prepare callees: {}", e)))?;

        let rows = stmt
            .query_map(params![symbol_id as i64], |row| {
                let edge = Edge {
                    id: Some(row.get::<_, i64>(0)? as u64),
                    source_id: Some(row.get::<_, i64>(1)? as u64),
                    target_id: Some(row.get::<_, i64>(2)? as u64),
                    source_name: row.get(3)?,
                    target_name: row.get(4)?,
                    kind: str_to_edge_kind(&row.get::<_, String>(5)?),
                    file_path: row.get::<_, Option<String>>(6)?.map(PathBuf::from),
                };
                let symbol = Symbol {
                    id: Some(row.get::<_, i64>(7)? as u64),
                    name: row.get(8)?,
                    kind: str_to_kind(&row.get::<_, String>(9)?),
                    file_path: PathBuf::from(row.get::<_, String>(10)?),
                    line_start: row.get::<_, i64>(11)? as usize,
                    line_end: row.get::<_, i64>(12)? as usize,
                    col_start: row.get::<_, i64>(13)? as usize,
                    col_end: row.get::<_, i64>(14)? as usize,
                    visibility: str_to_visibility(&row.get::<_, String>(15)?),
                    parent_name: row.get(16)?,
                    signature: row.get(17)?,
                    language: str_to_language(&row.get::<_, String>(18)?),
                    source: row.get(19)?,
                };
                Ok((edge, symbol))
            })
            .map_err(|e| NexusError::CodeGraph(format!("query callees: {}", e)))?;

        let mut results = Vec::new();
        for row in rows {
            results.push(row.map_err(|e| NexusError::CodeGraph(format!("row: {}", e)))?);
        }
        Ok(results)
    }

    /// Get a single symbol by its ID.
    pub fn get_symbol_by_id(&self, symbol_id: u64) -> Result<Option<Symbol>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, name, kind, file_path, line_start, line_end, col_start, col_end,
                        visibility, parent_name, signature, language, source
                 FROM symbols WHERE id = ?1",
            )
            .map_err(|e| NexusError::CodeGraph(format!("prepare get_by_id: {}", e)))?;

        let mut rows = stmt
            .query_map(params![symbol_id as i64], |row| {
                Ok(Symbol {
                    id: Some(row.get::<_, i64>(0)? as u64),
                    name: row.get(1)?,
                    kind: str_to_kind(&row.get::<_, String>(2)?),
                    file_path: PathBuf::from(row.get::<_, String>(3)?),
                    line_start: row.get::<_, i64>(4)? as usize,
                    line_end: row.get::<_, i64>(5)? as usize,
                    col_start: row.get::<_, i64>(6)? as usize,
                    col_end: row.get::<_, i64>(7)? as usize,
                    visibility: str_to_visibility(&row.get::<_, String>(8)?),
                    parent_name: row.get(9)?,
                    signature: row.get(10)?,
                    language: str_to_language(&row.get::<_, String>(11)?),
                    source: row.get(12)?,
                })
            })
            .map_err(|e| NexusError::CodeGraph(format!("query get_by_id: {}", e)))?;

        match rows.next() {
            Some(row) => Ok(Some(row.map_err(|e| NexusError::CodeGraph(format!("row: {}", e)))?)),
            None => Ok(None),
        }
    }

    /// Get all symbols defined in a given file.
    pub fn get_symbols_by_file(&self, file_path: &Path) -> Result<Vec<Symbol>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, name, kind, file_path, line_start, line_end, col_start, col_end,
                        visibility, parent_name, signature, language, source
                 FROM symbols WHERE file_path = ?1 ORDER BY line_start",
            )
            .map_err(|e| NexusError::CodeGraph(format!("prepare by_file: {}", e)))?;

        let rows = stmt
            .query_map(params![file_path.to_string_lossy()], |row| {
                Ok(Symbol {
                    id: Some(row.get::<_, i64>(0)? as u64),
                    name: row.get(1)?,
                    kind: str_to_kind(&row.get::<_, String>(2)?),
                    file_path: PathBuf::from(row.get::<_, String>(3)?),
                    line_start: row.get::<_, i64>(4)? as usize,
                    line_end: row.get::<_, i64>(5)? as usize,
                    col_start: row.get::<_, i64>(6)? as usize,
                    col_end: row.get::<_, i64>(7)? as usize,
                    visibility: str_to_visibility(&row.get::<_, String>(8)?),
                    parent_name: row.get(9)?,
                    signature: row.get(10)?,
                    language: str_to_language(&row.get::<_, String>(11)?),
                    source: row.get(12)?,
                })
            })
            .map_err(|e| NexusError::CodeGraph(format!("query by_file: {}", e)))?;

        let mut symbols = Vec::new();
        for row in rows {
            symbols.push(row.map_err(|e| NexusError::CodeGraph(format!("row: {}", e)))?);
        }
        Ok(symbols)
    }
}

fn kind_to_str(kind: &SymbolKind) -> &'static str {
    match kind {
        SymbolKind::Function => "function",
        SymbolKind::Method => "method",
        SymbolKind::Class => "class",
        SymbolKind::Struct => "struct",
        SymbolKind::Interface => "interface",
        SymbolKind::Trait => "trait",
        SymbolKind::Enum => "enum",
        SymbolKind::TypeAlias => "type_alias",
        SymbolKind::Constant => "constant",
        SymbolKind::Variable => "variable",
        SymbolKind::Module => "module",
        SymbolKind::Component => "component",
        SymbolKind::Impl => "impl",
        SymbolKind::Import => "import",
    }
}

fn str_to_kind(s: &str) -> SymbolKind {
    match s {
        "function" => SymbolKind::Function,
        "method" => SymbolKind::Method,
        "class" => SymbolKind::Class,
        "struct" => SymbolKind::Struct,
        "interface" => SymbolKind::Interface,
        "trait" => SymbolKind::Trait,
        "enum" => SymbolKind::Enum,
        "type_alias" => SymbolKind::TypeAlias,
        "constant" => SymbolKind::Constant,
        "variable" => SymbolKind::Variable,
        "module" => SymbolKind::Module,
        "component" => SymbolKind::Component,
        "impl" => SymbolKind::Impl,
        "import" => SymbolKind::Import,
        _ => SymbolKind::Variable,
    }
}

fn visibility_to_str(vis: &Visibility) -> &'static str {
    match vis {
        Visibility::Public => "public",
        Visibility::Private => "private",
        Visibility::Protected => "protected",
        Visibility::Default => "default",
    }
}

fn str_to_visibility(s: &str) -> Visibility {
    match s {
        "public" => Visibility::Public,
        "private" => Visibility::Private,
        "protected" => Visibility::Protected,
        _ => Visibility::Default,
    }
}

fn language_to_str(lang: &Language) -> &'static str {
    match lang {
        Language::Rust => "rust",
        Language::TypeScript => "typescript",
        Language::JavaScript => "javascript",
        Language::Python => "python",
        Language::Go => "go",
        Language::Unknown => "unknown",
    }
}

fn str_to_language(s: &str) -> Language {
    match s {
        "rust" => Language::Rust,
        "typescript" => Language::TypeScript,
        "javascript" => Language::JavaScript,
        "python" => Language::Python,
        "go" => Language::Go,
        _ => Language::Unknown,
    }
}

fn edge_kind_to_str(kind: &EdgeKind) -> &'static str {
    match kind {
        EdgeKind::Calls => "calls",
        EdgeKind::Imports => "imports",
        EdgeKind::Extends => "extends",
        EdgeKind::Implements => "implements",
        EdgeKind::Defines => "defines",
        EdgeKind::References => "references",
    }
}

fn str_to_edge_kind(s: &str) -> EdgeKind {
    match s {
        "calls" => EdgeKind::Calls,
        "imports" => EdgeKind::Imports,
        "extends" => EdgeKind::Extends,
        "implements" => EdgeKind::Implements,
        "defines" => EdgeKind::Defines,
        "references" => EdgeKind::References,
        _ => EdgeKind::References,
    }
}
