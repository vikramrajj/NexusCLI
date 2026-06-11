use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::NexusError;

pub type Result<T> = std::result::Result<T, NexusError>;

/// Kinds of symbols that can be extracted from source code.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
    Component,
    Impl,
    Import,
}

/// Visibility of a symbol.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Visibility {
    Public,
    Private,
    Protected,
    Default,
}

/// Supported languages.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Language {
    Rust,
    TypeScript,
    JavaScript,
    Python,
    Go,
    Unknown,
}

impl Language {
    /// Detect the language from a file extension.
    pub fn from_extension(ext: &str) -> Self {
        match ext {
            "rs" => Language::Rust,
            "ts" | "tsx" => Language::TypeScript,
            "js" | "jsx" | "mjs" => Language::JavaScript,
            "py" => Language::Python,
            "go" => Language::Go,
            _ => Language::Unknown,
        }
    }

    /// All language variants.
    pub fn all() -> Vec<Language> {
        vec![
            Language::Rust,
            Language::TypeScript,
            Language::JavaScript,
            Language::Python,
            Language::Go,
        ]
    }
}

/// A symbol extracted from source code.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Symbol {
    /// Unique ID (assigned after insertion into the store).
    pub id: Option<u64>,
    /// The symbol name.
    pub name: String,
    /// What kind of symbol this is.
    pub kind: SymbolKind,
    /// File path relative to project root.
    pub file_path: PathBuf,
    /// Start line (0-indexed).
    pub line_start: usize,
    /// End line (exclusive).
    pub line_end: usize,
    /// Start column (0-indexed).
    pub col_start: usize,
    /// End column (exclusive).
    pub col_end: usize,
    /// Visibility.
    pub visibility: Visibility,
    /// Parent symbol ID for methods inside classes/blocks.
    pub parent_name: Option<String>,
    /// Function/method signature.
    pub signature: String,
    /// Programming language.
    pub language: Language,
    /// Verbatim source code snippet.
    pub source: String,
}

/// Kinds of edges between symbols.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EdgeKind {
    Calls,
    Imports,
    Extends,
    Implements,
    Defines,
    References,
}

/// An edge between two symbols in the code graph.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Edge {
    /// Unique ID.
    pub id: Option<u64>,
    /// Source symbol ID (caller, importer).
    pub source_id: Option<u64>,
    /// Target symbol ID (callee, imported).
    pub target_id: Option<u64>,
    /// Source symbol name (before ID resolution).
    pub source_name: String,
    /// Target symbol name (before ID resolution).
    pub target_name: String,
    /// What kind of relationship.
    pub kind: EdgeKind,
    /// File where the call/import occurs.
    pub file_path: Option<PathBuf>,
}

/// The complete symbol graph for a project.
#[derive(Debug, Clone)]
pub struct SymbolGraph {
    /// All symbols in the project.
    pub symbols: Vec<Symbol>,
    /// All edges between symbols.
    pub edges: Vec<Edge>,
}

impl SymbolGraph {
    pub fn new() -> Self {
        Self {
            symbols: Vec::new(),
            edges: Vec::new(),
        }
    }

    /// Merge another graph into this one.
    pub fn merge(&mut self, other: SymbolGraph) {
        self.symbols.extend(other.symbols);
        self.edges.extend(other.edges);
    }

    /// Find symbols by name (case-insensitive substring match).
    pub fn find_by_name(&self, query: &str) -> Vec<&Symbol> {
        let query_lower = query.to_lowercase();
        self.symbols
            .iter()
            .filter(|s| s.name.to_lowercase().contains(&query_lower))
            .collect()
    }

    /// Find a symbol by name (exact match).
    pub fn find_exact(&self, name: &str) -> Vec<&Symbol> {
        self.symbols.iter().filter(|s| s.name == name).collect()
    }

    /// Find all callers of a given symbol.
    pub fn callers(&self, target: &Symbol) -> Vec<&Edge> {
        self.edges
            .iter()
            .filter(|e| e.kind == EdgeKind::Calls && e.target_name == target.name)
            .collect()
    }

    /// Find all callees of a given symbol.
    pub fn callees(&self, source: &Symbol) -> Vec<&Edge> {
        self.edges
            .iter()
            .filter(|e| e.kind == EdgeKind::Calls && e.source_name == source.name)
            .collect()
    }
}

impl Default for SymbolGraph {
    fn default() -> Self {
        Self::new()
    }
}
