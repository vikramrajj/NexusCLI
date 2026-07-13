//! Agent tools: read files and query the code graph / memory.

use std::path::{Path, PathBuf};

use crate::codegen::query;
use crate::codegen::store::CodeStore;
use crate::error::NexusError;
use crate::memory::search::search_entries;
use crate::memory::store::MemoryStore;

/// Shared context for tool execution.
pub struct ToolContext<'a> {
    pub project_root: &'a Path,
    pub store: Option<&'a CodeStore>,
    pub memory: Option<&'a MemoryStore>,
}

/// Result of running a tool.
#[derive(Debug, Clone)]
pub struct ToolResult {
    pub name: String,
    pub output: String,
}

/// Description of available tools (for system prompts).
pub fn available_tools() -> &'static str {
    r#"Available tools (invoke by writing a line TOOL name arg):
- TOOL graph_search <query>     Full-text search symbols in the code graph
- TOOL graph_explore <name>     Show symbol, callers, and callees
- TOOL graph_impact <name>      Transitive impact of changing a symbol
- TOOL read_file <path>         Read a project file (max 32KB)
- TOOL memory_search <query>    Search cross-session memory
"#
}

/// Run a single tool by name.
pub fn run_tool(ctx: &ToolContext, name: &str, arg: &str) -> Result<ToolResult, NexusError> {
    let output = match name {
        "graph_search" => tool_graph_search(ctx, arg)?,
        "graph_explore" => tool_graph_explore(ctx, arg)?,
        "graph_impact" => tool_graph_impact(ctx, arg)?,
        "read_file" => tool_read_file(ctx, arg)?,
        "memory_search" => tool_memory_search(ctx, arg)?,
        other => format!("unknown tool: {}", other),
    };
    Ok(ToolResult {
        name: name.to_string(),
        output,
    })
}

/// Parse tool invocations from model text: lines starting with `TOOL `.
pub fn parse_tool_calls(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("TOOL ") {
            let mut parts = rest.splitn(2, char::is_whitespace);
            if let Some(name) = parts.next() {
                let arg = parts.next().unwrap_or("").trim().to_string();
                if !name.is_empty() {
                    out.push((name.to_string(), arg));
                }
            }
        }
    }
    out
}

fn tool_graph_search(ctx: &ToolContext, query_str: &str) -> Result<String, NexusError> {
    let store = ctx
        .store
        .ok_or_else(|| NexusError::CodeGraph("code graph not available; run nexus index".into()))?;
    let results = query::search_symbols(store, query_str)?;
    if results.is_empty() {
        return Ok(format!("No symbols matching '{}'", query_str));
    }
    let mut lines = Vec::new();
    for sym in results.iter().take(20) {
        lines.push(format!(
            "{} {:?} {}:{}",
            sym.name,
            sym.kind,
            sym.file_path.display(),
            sym.line_start + 1
        ));
    }
    Ok(lines.join("\n"))
}

fn find_by_name(store: &CodeStore, name: &str) -> Result<Option<crate::codegen::graph::Symbol>, NexusError> {
    let symbols = store.load_symbols()?;
    let exact = symbols.iter().find(|s| s.name == name);
    if let Some(s) = exact {
        return Ok(Some(s.clone()));
    }
    Ok(symbols.into_iter().find(|s| s.name.contains(name)))
}

fn tool_graph_explore(ctx: &ToolContext, name: &str) -> Result<String, NexusError> {
    let store = ctx
        .store
        .ok_or_else(|| NexusError::CodeGraph("code graph not available; run nexus index".into()))?;
    let sym = find_by_name(store, name)?
        .ok_or_else(|| NexusError::CodeGraph(format!("symbol '{}' not found", name)))?;
    let id = sym
        .id
        .ok_or_else(|| NexusError::CodeGraph("symbol has no id".into()))?;
    let (sym, callers, callees) = query::explore_symbol(store, id)?;
    let mut out = format!(
        "Symbol: {} {:?} @ {}:{} sig={}\n",
        sym.name,
        sym.kind,
        sym.file_path.display(),
        sym.line_start + 1,
        sym.signature
    );
    out.push_str(&format!("Callers ({}):\n", callers.len()));
    for (_, c) in callers.iter().take(15) {
        out.push_str(&format!(
            "  <- {} {}\n",
            c.name,
            c.file_path.display()
        ));
    }
    out.push_str(&format!("Callees ({}):\n", callees.len()));
    for (_, c) in callees.iter().take(15) {
        out.push_str(&format!(
            "  -> {} {}\n",
            c.name,
            c.file_path.display()
        ));
    }
    Ok(out)
}

fn tool_graph_impact(ctx: &ToolContext, name: &str) -> Result<String, NexusError> {
    let store = ctx
        .store
        .ok_or_else(|| NexusError::CodeGraph("code graph not available; run nexus index".into()))?;
    let sym = find_by_name(store, name)?
        .ok_or_else(|| NexusError::CodeGraph(format!("symbol '{}' not found", name)))?;
    let id = sym
        .id
        .ok_or_else(|| NexusError::CodeGraph("symbol has no id".into()))?;
    let impacted = query::impact(store, id, 5)?;
    if impacted.is_empty() {
        return Ok(format!("No impact for {}", name));
    }
    let mut lines = vec![format!("Impact of {} ({} symbols):", name, impacted.len())];
    for (s, depth) in impacted.iter().take(30) {
        lines.push(format!(
            "  [d{}] {} {:?} {}",
            depth,
            s.name,
            s.kind,
            s.file_path.display()
        ));
    }
    Ok(lines.join("\n"))
}

fn tool_read_file(ctx: &ToolContext, rel: &str) -> Result<String, NexusError> {
    let path = resolve_under_root(ctx.project_root, Path::new(rel))?;
    let meta = std::fs::metadata(&path).map_err(NexusError::Io)?;
    if meta.len() > 32 * 1024 {
        return Ok(format!(
            "file too large ({} bytes); max 32KB for agent tools",
            meta.len()
        ));
    }
    let content = std::fs::read_to_string(&path).map_err(NexusError::Io)?;
    Ok(content)
}

fn tool_memory_search(ctx: &ToolContext, query_str: &str) -> Result<String, NexusError> {
    let mem = match ctx.memory {
        Some(m) => m,
        None => return Ok("memory store not available".into()),
    };
    let hits = search_entries(mem.list(), query_str, None);
    if hits.is_empty() {
        return Ok(format!("No memory matching '{}'", query_str));
    }
    let mut lines = Vec::new();
    for e in hits.iter().take(20) {
        lines.push(format!(
            "[{}] ({}) {}",
            e.id,
            e.kind.as_str(),
            e.content
        ));
    }
    Ok(lines.join("\n"))
}

fn resolve_under_root(root: &Path, rel: &Path) -> Result<PathBuf, NexusError> {
    let joined = if rel.is_absolute() {
        rel.to_path_buf()
    } else {
        root.join(rel)
    };
    let canon = joined.canonicalize().map_err(NexusError::Io)?;
    let root_canon = root.canonicalize().map_err(NexusError::Io)?;
    if !canon.starts_with(&root_canon) {
        return Err(NexusError::PermissionDenied { path: canon });
    }
    Ok(canon)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_tool_lines() {
        let text = "I need data\nTOOL graph_search FileWalker\nTOOL read_file src/lib.rs\nDone";
        let calls = parse_tool_calls(text);
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].0, "graph_search");
        assert_eq!(calls[0].1, "FileWalker");
        assert_eq!(calls[1].0, "read_file");
    }
}
