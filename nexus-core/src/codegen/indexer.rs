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

        // Build a name → ID lookup map
        let name_id_map: std::collections::HashMap<String, u64> = all_symbols
            .iter()
            .zip(symbol_ids.iter())
            .map(|(sym, &id)| (sym.name.clone(), id))
            .collect();

        // Resolve edge source/target IDs from names
        for edge in &mut all_edges {
            let source_id = name_id_map.get(&edge.source_name).copied();
            let target_id = name_id_map.get(&edge.target_name).copied();

            // Only keep edges where both ends resolve
            if let (Some(sid), Some(tid)) = (source_id, target_id) {
                edge.source_id = Some(sid);
                edge.target_id = Some(tid);
            }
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
                if dir_name == ".git" || dir_name == "target" || dir_name == "node_modules" {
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
