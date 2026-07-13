use std::path::PathBuf;

use crate::codegen::graph::{Edge, Symbol};
use crate::codegen::parser::CodeParser;
use crate::codegen::store::CodeStore;
use crate::error::NexusError;

pub type Result<T> = std::result::Result<T, NexusError>;

/// Orchestrates project indexing: walk → parse → store.
///
/// Traverses the project directory, parses every supported source file
/// with tree-sitter, resolves caller/callee references to symbol IDs,
/// and persists the full symbol graph into the SQLite-backed CodeStore.
pub struct Indexer {
    root: PathBuf,
    extensions: Vec<&'static str>,
}

impl Indexer {
    /// Create a new indexer rooted at the given directory.
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            extensions: vec!["rs", "ts", "tsx", "js", "jsx", "mjs", "py", "go"],
        }
    }

    /// Index the project rooted at `self.root` into the given store.
    ///
    /// Clears existing data before indexing so every run is a full rebuild.
    pub fn index(&self, store: &CodeStore) -> Result<()> {
        store.clear().map_err(|e| NexusError::CodeGraph(format!("clear: {}", e)))?;

        let mut all_symbols: Vec<Symbol> = Vec::new();
        let mut all_edges: Vec<Edge> = Vec::new();

        let mut parser = CodeParser::new();

        self.collect_files(&self.root, &mut all_symbols, &mut all_edges, &mut parser)?;

        // Insert all symbols first, then resolve edge IDs
        let symbol_ids = store.insert_symbols(&all_symbols).map_err(|e| {
            NexusError::CodeGraph(format!("insert symbols: {}", e))
        })?;

        // Build a name → [(id, file_path)] multi-map for disambiguation
        let name_map: std::collections::HashMap<String, Vec<(u64, PathBuf)>> = {
            let mut map: std::collections::HashMap<String, Vec<(u64, PathBuf)>> =
                std::collections::HashMap::new();
            for (sym, &id) in all_symbols.iter().zip(symbol_ids.iter()) {
                map.entry(sym.name.clone())
                    .or_default()
                    .push((id, sym.file_path.clone()));
            }
            map
        };

        // Resolve edge source/target IDs from names.
        // When multiple symbols share a name, prefer one in the same file
        // as the edge's file_path. If still ambiguous, pick the first.
        for edge in &mut all_edges {
            edge.source_id = resolve_name(&name_map, &edge.source_name, edge.file_path.as_deref());
            edge.target_id = resolve_name(&name_map, &edge.target_name, edge.file_path.as_deref());
        }

        // Filter out unresolved edges
        let resolved_edges: Vec<&Edge> = all_edges
            .iter()
            .filter(|e| e.source_id.is_some() && e.target_id.is_some())
            .collect();

        if !resolved_edges.is_empty() {
            let edges_slice: Vec<Edge> = resolved_edges.iter().map(|&e| e.clone()).collect();
            store.insert_edges(&edges_slice).map_err(|e| {
                NexusError::CodeGraph(format!("insert edges: {}", e))
            })?;
        }

        Ok(())
    }

    fn collect_files(
        &self,
        dir: &std::path::Path,
        symbols: &mut Vec<Symbol>,
        edges: &mut Vec<Edge>,
        parser: &mut CodeParser,
    ) -> Result<()> {
        let entries = std::fs::read_dir(dir).map_err(|e| {
            NexusError::CodeGraph(format!("read dir {}: {}", dir.display(), e))
        })?;

        for entry in entries {
            let entry = entry.map_err(|e| {
                NexusError::CodeGraph(format!("dir entry: {}", e))
            })?;
            let path = entry.path();

            if path.is_dir() {
                let dir_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if is_skipped_dir(dir_name) {
                    continue;
                }
                self.collect_files(&path, symbols, edges, parser)?;
            } else if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                if self.extensions.contains(&ext) {
                    let source = std::fs::read_to_string(&path).map_err(|e| {
                        NexusError::CodeGraph(format!("read {}: {}", path.display(), e))
                    })?;

                    // Make path relative to root
                    let rel_path = path
                        .strip_prefix(&self.root)
                        .unwrap_or(&path)
                        .to_path_buf();

                    let (mut file_symbols, mut file_edges) = parser
                        .parse_file(&rel_path, &source)
                        .map_err(|e| {
                            NexusError::CodeGraph(format!(
                                "parse {}: {}",
                                path.display(),
                                e
                            ))
                        })?;

                    // Rewrite file paths to be relative
                    for sym in &mut file_symbols {
                        sym.file_path = rel_path.clone();
                    }
                    for edge in &mut file_edges {
                        edge.file_path = Some(rel_path.clone());
                    }

                    symbols.append(&mut file_symbols);
                    edges.append(&mut file_edges);
                }
            }
        }
        Ok(())
    }
}

/// Directories that should never be indexed (build artifacts, VCS, deps).
fn is_skipped_dir(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | ".svn"
            | ".hg"
            | ".nexus"
            | "target"
            | "node_modules"
            | ".venv"
            | "venv"
            | "__pycache__"
            | ".mypy_cache"
            | ".pytest_cache"
            | "dist"
            | "build"
            | "vendor"
            | ".next"
            | ".turbo"
            | "coverage"
            | ".idea"
            | ".vscode"
    )
}

/// Resolve a symbol name to an ID using a multi-map.
/// When multiple symbols share the name, prefer one in the same file
/// as `edge_file`. Falls back to the first match.
fn resolve_name(
    name_map: &std::collections::HashMap<String, Vec<(u64, PathBuf)>>,
    name: &str,
    edge_file: Option<&std::path::Path>,
) -> Option<u64> {
    let candidates = name_map.get(name)?;
    if candidates.len() == 1 {
        return Some(candidates[0].0);
    }
    // Try same-file preference
    if let Some(edge_file) = edge_file {
        if let Some((id, _)) = candidates.iter().find(|(_, fp)| fp == edge_file) {
            return Some(*id);
        }
    }
    // Fall back to first match
    candidates.first().map(|(id, _)| *id)
}
