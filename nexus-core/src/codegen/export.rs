//! Machine-readable JSON export for graph queries (agents and scripts).

use serde_json::{json, Value};

use crate::codegen::graph::Symbol;
use crate::codegen::query;
use crate::codegen::store::CodeStore;
use crate::error::NexusError;

pub type Result<T> = std::result::Result<T, NexusError>;

fn symbol_json(sym: &Symbol) -> Value {
    json!({
        "id": sym.id,
        "name": sym.name,
        "kind": format!("{:?}", sym.kind).to_lowercase(),
        "file": sym.file_path.display().to_string(),
        "line_start": sym.line_start + 1,
        "line_end": sym.line_end,
        "signature": sym.signature,
        "language": format!("{:?}", sym.language).to_lowercase(),
    })
}

/// Find a symbol by exact name, then substring.
pub fn find_symbol(store: &CodeStore, name: &str) -> Result<Option<Symbol>> {
    let symbols = store.load_symbols()?;
    if let Some(s) = symbols.iter().find(|s| s.name == name) {
        return Ok(Some(s.clone()));
    }
    Ok(symbols.into_iter().find(|s| s.name.contains(name)))
}

/// Export FTS search results as JSON.
pub fn export_search(store: &CodeStore, query_str: &str) -> Result<Value> {
    let hits = query::search_symbols(store, query_str)?;
    Ok(json!({
        "kind": "search",
        "query": query_str,
        "count": hits.len(),
        "symbols": hits.iter().map(symbol_json).collect::<Vec<_>>(),
    }))
}

/// Export explore pack (symbol + callers + callees).
pub fn export_explore(store: &CodeStore, name: &str) -> Result<Value> {
    let sym = find_symbol(store, name)?
        .ok_or_else(|| NexusError::CodeGraph(format!("symbol '{}' not found", name)))?;
    let id = sym
        .id
        .ok_or_else(|| NexusError::CodeGraph("symbol has no id".into()))?;
    let (sym, callers, callees) = query::explore_symbol(store, id)?;
    Ok(json!({
        "kind": "explore",
        "symbol": symbol_json(&sym),
        "callers": callers.iter().map(|(_, s)| symbol_json(s)).collect::<Vec<_>>(),
        "callees": callees.iter().map(|(_, s)| symbol_json(s)).collect::<Vec<_>>(),
    }))
}

/// Export impact analysis as JSON.
pub fn export_impact(store: &CodeStore, name: &str, depth: usize) -> Result<Value> {
    let sym = find_symbol(store, name)?
        .ok_or_else(|| NexusError::CodeGraph(format!("symbol '{}' not found", name)))?;
    let id = sym
        .id
        .ok_or_else(|| NexusError::CodeGraph("symbol has no id".into()))?;
    let impacted = query::impact(store, id, depth)?;
    Ok(json!({
        "kind": "impact",
        "symbol": symbol_json(&sym),
        "depth": depth,
        "count": impacted.len(),
        "impacted": impacted.iter().map(|(s, d)| json!({
            "depth": d,
            "symbol": symbol_json(s),
        })).collect::<Vec<_>>(),
    }))
}

/// Combined pack: explore + limited impact for one symbol.
pub fn export_pack(store: &CodeStore, name: &str, depth: usize) -> Result<Value> {
    let explore = export_explore(store, name)?;
    let impact = export_impact(store, name, depth)?;
    Ok(json!({
        "kind": "pack",
        "explore": explore,
        "impact": impact,
    }))
}
