use std::collections::{HashSet, VecDeque};
use std::path::Path;

use crate::codegen::graph::{Edge, Symbol};
use crate::codegen::store::CodeStore;
use crate::error::NexusError;

pub type Result<T> = std::result::Result<T, NexusError>;

/// Result of exploring a symbol: the symbol itself, its callers, and its callees.
pub type ExploreResult = (Symbol, Vec<(Edge, Symbol)>, Vec<(Edge, Symbol)>);

/// Full-text search across all symbols.
pub fn search_symbols(store: &CodeStore, query: &str) -> Result<Vec<Symbol>> {
    store.search(query)
}

/// Load all symbols from the store.
pub fn all_symbols(store: &CodeStore) -> Result<Vec<Symbol>> {
    store.load_symbols()
}

/// Get a single symbol by ID.
pub fn node(store: &CodeStore, symbol_id: u64) -> Result<Option<Symbol>> {
    store.get_symbol_by_id(symbol_id)
}

/// Get all symbols defined in a given file.
pub fn file_symbols(store: &CodeStore, file_path: &Path) -> Result<Vec<Symbol>> {
    store.get_symbols_by_file(file_path)
}

/// Explore a symbol: return the symbol itself, its callers, and its callees.
pub fn explore_symbol(store: &CodeStore, symbol_id: u64) -> Result<ExploreResult> {
    let sym = store
        .get_symbol_by_id(symbol_id)?
        .ok_or_else(|| NexusError::CodeGraph(format!("symbol {} not found", symbol_id)))?;

    let callers = store.callers(symbol_id)?;
    let callees = store.callees(symbol_id)?;

    Ok((sym, callers, callees))
}

/// Impact analysis: find all symbols transitively affected by changing
/// the given symbol. Traverses the call graph upward (who calls this,
/// who calls them, etc.) up to `depth` levels.
///
/// Returns a list of (symbol, depth) pairs, where depth is the distance
/// from the starting symbol. The starting symbol itself is not included.
pub fn impact(store: &CodeStore, symbol_id: u64, max_depth: usize) -> Result<Vec<(Symbol, u32)>> {
    let mut visited: HashSet<u64> = HashSet::new();
    visited.insert(symbol_id);

    let mut queue: VecDeque<(u64, u32)> = VecDeque::new();
    queue.push_back((symbol_id, 0));

    let mut results: Vec<(Symbol, u32)> = Vec::new();

    while let Some((current_id, depth)) = queue.pop_front() {
        if depth >= max_depth as u32 {
            continue;
        }

        let callers = store.callers(current_id)?;
        for (_, caller_sym) in callers {
            if let Some(cid) = caller_sym.id {
                if !visited.contains(&cid) {
                    visited.insert(cid);
                    results.push((caller_sym.clone(), depth + 1));
                    queue.push_back((cid, depth + 1));
                }
            }
        }
    }

    Ok(results)
}
