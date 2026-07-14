//! Minimal MCP-compatible JSON-RPC tool surface over shared core handlers.
//!
//! Transport is stdio-friendly: one JSON object per request, one per response.
//! In-process tests call [`dispatch`] / [`handle_tools_call`] directly.

use serde_json::{json, Map, Value};
use std::path::Path;

use crate::agent::tools::{run_tool, ToolContext};
use crate::codegen::store::CodeStore;
use crate::error::NexusError;
use crate::memory::store::MemoryStore;

/// Context for MCP tool execution (same core as CLI agent tools).
pub struct McpContext<'a> {
    pub project_root: &'a Path,
    pub store: Option<&'a CodeStore>,
    pub memory: Option<&'a MemoryStore>,
}

/// List tools in MCP `tools/list` shape.
pub fn list_tools() -> Value {
    json!({
        "tools": [
            {
                "name": "graph_search",
                "description": "Full-text search symbols in the local code graph",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string" }
                    },
                    "required": ["query"]
                }
            },
            {
                "name": "graph_explore",
                "description": "Show a symbol with callers and callees",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" }
                    },
                    "required": ["name"]
                }
            },
            {
                "name": "graph_impact",
                "description": "Transitive impact of changing a symbol",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" }
                    },
                    "required": ["name"]
                }
            },
            {
                "name": "memory_search",
                "description": "Search cross-session project memory",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string" }
                    },
                    "required": ["query"]
                }
            }
        ]
    })
}

/// Call a named tool with MCP-style arguments object.
pub fn handle_tools_call(
    ctx: &McpContext,
    name: &str,
    arguments: &Value,
) -> Result<Value, NexusError> {
    let arg = match name {
        "graph_search" | "memory_search" => arguments
            .get("query")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
        "graph_explore" | "graph_impact" => arguments
            .get("name")
            .and_then(|v| v.as_str())
            .or_else(|| arguments.get("query").and_then(|v| v.as_str()))
            .unwrap_or(""),
        _ => {
            return Ok(json!({
                "isError": true,
                "content": [{ "type": "text", "text": format!("unknown tool: {}", name) }]
            }));
        }
    };

    let tool_ctx = ToolContext {
        project_root: ctx.project_root,
        store: ctx.store,
        memory: ctx.memory,
    };
    let result = run_tool(&tool_ctx, name, arg)?;
    Ok(json!({
        "content": [{ "type": "text", "text": result.output }],
        "isError": false
    }))
}

/// Dispatch a single JSON-RPC request object.
pub fn dispatch(ctx: &McpContext, request: &Value) -> Value {
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    let method = request
        .get("method")
        .and_then(|m| m.as_str())
        .unwrap_or("");

    match method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": "2024-11-05",
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "nexus", "version": env!("CARGO_PKG_VERSION") }
            }
        }),
        "tools/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": list_tools()
        }),
        "tools/call" => {
            let params = request.get("params").cloned().unwrap_or(json!({}));
            let name = params
                .get("name")
                .and_then(|n| n.as_str())
                .unwrap_or("");
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or(json!({}));
            match handle_tools_call(ctx, name, &arguments) {
                Ok(result) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": result
                }),
                Err(e) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32000, "message": e.to_string() }
                }),
            }
        }
        "ping" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {}
        }),
        other => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {
                "code": -32601,
                "message": format!("method not found: {}", other)
            }
        }),
    }
}

/// Run a stdio MCP server loop (one JSON line per request).
pub fn run_stdio_server(ctx: &McpContext) -> Result<(), NexusError> {
    use std::io::{BufRead, Write};
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line.map_err(NexusError::Io)?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let req: Value = serde_json::from_str(line).map_err(|e| {
            NexusError::History(format!("mcp json parse: {}", e))
        })?;
        // Support Content-Length framed messages minimally by ignoring non-JSON noise.
        if req.get("method").is_none() && req.get("jsonrpc").is_none() {
            continue;
        }
        let resp = dispatch(ctx, &req);
        let out = serde_json::to_string(&resp)
            .map_err(|e| NexusError::History(format!("mcp encode: {}", e)))?;
        writeln!(stdout, "{}", out).map_err(NexusError::Io)?;
        stdout.flush().map_err(NexusError::Io)?;
    }
    Ok(())
}

/// Helper for tests: build arguments object.
pub fn args_map(pairs: &[(&str, &str)]) -> Value {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert((*k).to_string(), Value::String((*v).to_string()));
    }
    Value::Object(m)
}
