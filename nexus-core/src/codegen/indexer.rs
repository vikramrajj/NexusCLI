//! Project indexing: walk -> parse -> resolve edges -> store.
//!
//! Supports incremental reindex via content fingerprints: when all source
//! files are unchanged, a second `index` call skips reparsing entirely.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::codegen::graph::{Edge, Symbol, SymbolKind};
use crate::codegen::parser::CodeParser;
use crate::codegen::resolve::{import_hints_from_names, resolve_name, ResolveCandidate};
use crate::codegen::store::CodeStore;
use crate::engine::gitignore::GitIgnoreFilter;
use crate::error::NexusError;

pub type Result<T> = std::result::Result<T, NexusError>;

/// Options controlling indexing behaviour.
#[derive(Debug, Clone, Default)]
pub struct IndexOptions {
    /// When true, always wipe and rebuild even if fingerprints match.
    pub force: bool,
}

/// Statistics from an index run (used by CLI and tests).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IndexStats {
    pub files_seen: usize,
    pub files_parsed: usize,
    pub files_skipped: usize,
    pub symbols: usize,
    pub edges: usize,
    /// True when the run reused the existing DB without reparsing.
    pub reused: bool,
}

/// Orchestrates project indexing.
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

    /// Index with default options (incremental when possible).
    pub fn index(&self, store: &CodeStore) -> Result<IndexStats> {
        self.index_with_options(store, IndexOptions::default())
    }

    /// Index with explicit options.
    pub fn index_with_options(
        &self,
        store: &CodeStore,
        options: IndexOptions,
    ) -> Result<IndexStats> {
        let files = self.discover_source_files()?;
        let mut current: Vec<(PathBuf, String, i64, i64)> = Vec::with_capacity(files.len());
        for abs in &files {
            let rel = abs
                .strip_prefix(&self.root)
                .unwrap_or(abs)
                .to_path_buf();
            let source = std::fs::read_to_string(abs).map_err(|e| {
                NexusError::CodeGraph(format!("read {}: {}", abs.display(), e))
            })?;
            let meta = std::fs::metadata(abs).ok();
            let mtime = meta
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let size = meta.map(|m| m.len() as i64).unwrap_or(0);
            let fp = content_fingerprint(&source);
            current.push((rel, fp, mtime, size));
        }

        if !options.force {
            let stored = store.load_fingerprints()?;
            if fingerprints_match(&current, &stored) {
                let symbols = store.load_symbols()?.len();
                let edges = store.load_edges()?.len();
                return Ok(IndexStats {
                    files_seen: current.len(),
                    files_parsed: 0,
                    files_skipped: current.len(),
                    symbols,
                    edges,
                    reused: true,
                });
            }
        }

        // Full rebuild
        store.clear()?;

        let mut all_symbols: Vec<Symbol> = Vec::new();
        let mut all_edges: Vec<Edge> = Vec::new();
        let mut parser = CodeParser::new();
        let mut parsed = 0usize;

        for (rel, _fp, _mtime, _size) in &current {
            let abs = self.root.join(rel);
            let source = std::fs::read_to_string(&abs).map_err(|e| {
                NexusError::CodeGraph(format!("read {}: {}", abs.display(), e))
            })?;
            let (mut file_symbols, mut file_edges) = parser
                .parse_file(rel, &source)
                .map_err(|e| {
                    NexusError::CodeGraph(format!("parse {}: {}", abs.display(), e))
                })?;
            for sym in &mut file_symbols {
                sym.file_path = rel.clone();
            }
            for edge in &mut file_edges {
                edge.file_path = Some(rel.clone());
            }
            all_symbols.append(&mut file_symbols);
            all_edges.append(&mut file_edges);
            parsed += 1;
        }

        let symbol_ids = store.insert_symbols(&all_symbols).map_err(|e| {
            NexusError::CodeGraph(format!("insert symbols: {}", e))
        })?;

        // name -> candidates
        let mut name_map: HashMap<String, Vec<ResolveCandidate>> = HashMap::new();
        for (sym, &id) in all_symbols.iter().zip(symbol_ids.iter()) {
            name_map
                .entry(sym.name.clone())
                .or_default()
                .push(ResolveCandidate {
                    id,
                    file_path: sym.file_path.clone(),
                });
        }

        // imports by file for resolution hints
        let mut imports_by_file: HashMap<PathBuf, Vec<String>> = HashMap::new();
        for sym in &all_symbols {
            if sym.kind == SymbolKind::Import {
                imports_by_file
                    .entry(sym.file_path.clone())
                    .or_default()
                    .push(sym.name.clone());
            }
        }

        for edge in &mut all_edges {
            let hints = edge
                .file_path
                .as_ref()
                .and_then(|fp| imports_by_file.get(fp))
                .map(|names| import_hints_from_names(names.iter().map(|s| s.as_str())))
                .unwrap_or_default();
            edge.source_id = resolve_name(
                &name_map,
                &edge.source_name,
                edge.file_path.as_deref(),
                &hints,
            );
            edge.target_id = resolve_name(
                &name_map,
                &edge.target_name,
                edge.file_path.as_deref(),
                &hints,
            );
        }

        let resolved: Vec<Edge> = all_edges
            .into_iter()
            .filter(|e| e.source_id.is_some() && e.target_id.is_some())
            .collect();

        if !resolved.is_empty() {
            store.insert_edges(&resolved).map_err(|e| {
                NexusError::CodeGraph(format!("insert edges: {}", e))
            })?;
        }

        let fp_rows: Vec<(String, String, i64, i64)> = current
            .iter()
            .map(|(rel, fp, mtime, size)| {
                (
                    rel.to_string_lossy().to_string(),
                    fp.clone(),
                    *mtime,
                    *size,
                )
            })
            .collect();
        store.replace_fingerprints(&fp_rows)?;

        let edge_count = store.load_edges()?.len();
        Ok(IndexStats {
            files_seen: current.len(),
            files_parsed: parsed,
            files_skipped: 0,
            symbols: all_symbols.len(),
            edges: edge_count,
            reused: false,
        })
    }

    /// Discover source files under root, respecting .gitignore and skip dirs.
    pub fn discover_source_files(&self) -> Result<Vec<PathBuf>> {
        let gitignore = GitIgnoreFilter::load(&self.root).ok().flatten();
        let mut out = Vec::new();
        self.walk_collect(&self.root, gitignore.as_ref(), &mut out)?;
        out.sort();
        Ok(out)
    }

    fn walk_collect(
        &self,
        dir: &Path,
        gitignore: Option<&GitIgnoreFilter>,
        out: &mut Vec<PathBuf>,
    ) -> Result<()> {
        let entries = std::fs::read_dir(dir).map_err(|e| {
            NexusError::CodeGraph(format!("read dir {}: {}", dir.display(), e))
        })?;

        for entry in entries {
            let entry = entry.map_err(|e| NexusError::CodeGraph(format!("dir entry: {}", e)))?;
            let path = entry.path();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");

            let rel = path
                .strip_prefix(&self.root)
                .unwrap_or(&path)
                .to_path_buf();

            if path.is_dir() {
                if is_skipped_dir(name) {
                    continue;
                }
                // Skip gitignored directories
                if let Some(gi) = gitignore {
                    if gi.is_ignored(&rel) {
                        continue;
                    }
                }
                self.walk_collect(&path, gitignore, out)?;
            } else if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                if !self.extensions.contains(&ext) {
                    continue;
                }
                if let Some(gi) = gitignore {
                    if gi.is_ignored(&rel) {
                        continue;
                    }
                }
                out.push(path);
            }
        }
        Ok(())
    }
}

/// Stable content fingerprint (FNV-1a 64-bit as hex).
pub fn content_fingerprint(source: &str) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hasher);
    // Include length to reduce accidental collisions for empty-ish files.
    source.len().hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn fingerprints_match(
    current: &[(PathBuf, String, i64, i64)],
    stored: &HashMap<String, String>,
) -> bool {
    if current.len() != stored.len() {
        return false;
    }
    for (rel, fp, _, _) in current {
        let key = rel.to_string_lossy();
        match stored.get(key.as_ref()) {
            Some(s) if s == fp => {}
            _ => return false,
        }
    }
    true
}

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
