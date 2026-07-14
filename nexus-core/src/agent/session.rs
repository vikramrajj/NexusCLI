//! Multi-turn agent session with a simple tool loop.
//!
//! Offline mode runs local tools without any LLM API key.

use std::path::Path;

use super::provider::{ChatMessage, ChatProvider};
use super::tools::{self, ToolContext, available_tools};
use crate::codegen::store::CodeStore;
use crate::error::NexusError;
use crate::memory::store::MemoryStore;

/// Final agent reply after optional tool rounds.
#[derive(Debug, Clone)]
pub struct AgentReply {
    pub text: String,
    pub tool_traces: Vec<String>,
}

/// Runs a user question against a chat provider with local tools.
pub struct AgentSession<'a> {
    pub provider: &'a dyn ChatProvider,
    pub project_root: &'a Path,
    pub store: Option<&'a CodeStore>,
    pub memory: Option<&'a MemoryStore>,
    pub max_tool_rounds: usize,
}

impl<'a> AgentSession<'a> {
    pub fn run(&self, question: &str) -> Result<AgentReply, NexusError> {
        let system = format!(
            "You are Nexus, a coding assistant with a local code graph and memory.\n\
             Prefer TOOL lines when you need repository facts instead of guessing.\n\
             After tools return, answer clearly and cite symbol names/files.\n\n{}",
            available_tools()
        );

        let mut messages = vec![
            ChatMessage::system(system),
            ChatMessage::user(question),
        ];
        let mut tool_traces = Vec::new();

        for _ in 0..self.max_tool_rounds.max(1) {
            let reply = self.provider.complete(&messages)?;
            let calls = tools::parse_tool_calls(&reply);
            if calls.is_empty() {
                return Ok(AgentReply {
                    text: reply,
                    tool_traces,
                });
            }

            messages.push(ChatMessage::assistant(reply));
            let ctx = ToolContext {
                project_root: self.project_root,
                store: self.store,
                memory: self.memory,
            };
            for (name, arg) in calls {
                let result = tools::run_tool(&ctx, &name, &arg)?;
                let trace = format!("TOOL {} {} -> {} bytes", name, arg, result.output.len());
                tool_traces.push(trace);
                messages.push(ChatMessage::tool(
                    &name,
                    format!("[tool {}]\n{}", name, result.output),
                ));
            }
            messages.push(ChatMessage::user(
                "Using the tool results above, answer the original question.",
            ));
        }

        let text = self.provider.complete(&messages)?;
        Ok(AgentReply { text, tool_traces })
    }
}

/// Offline / tool-only session: no LLM required.
pub struct OfflineAgentSession<'a> {
    pub project_root: &'a Path,
    pub store: Option<&'a CodeStore>,
    pub memory: Option<&'a MemoryStore>,
}

impl<'a> OfflineAgentSession<'a> {
    /// Answer a question using only local graph + memory tools.
    pub fn run(&self, question: &str) -> Result<AgentReply, NexusError> {
        let ctx = ToolContext {
            project_root: self.project_root,
            store: self.store,
            memory: self.memory,
        };
        let mut tool_traces = Vec::new();
        let mut sections: Vec<String> = Vec::new();
        sections.push(format!("# Offline answer\n\nQuestion: {}\n", question));

        // Always search memory for the full question.
        match tools::run_tool(&ctx, "memory_search", question) {
            Ok(r) => {
                tool_traces.push(format!(
                    "TOOL memory_search {} -> {} bytes",
                    question,
                    r.output.len()
                ));
                sections.push(format!("## Memory\n{}\n", r.output));
            }
            Err(e) => sections.push(format!("## Memory\n(error: {})\n", e)),
        }

        // Extract identifier-like tokens for graph search / explore.
        let tokens = extract_identifiers(question);
        let mut searched = 0usize;
        for token in &tokens {
            if searched >= 5 {
                break;
            }
            if token.len() < 3 {
                continue;
            }
            let skip = matches!(
                token.to_lowercase().as_str(),
                "who" | "what" | "where" | "when" | "does" | "call" | "calls" | "the"
                    | "and" | "for" | "with" | "from" | "this" | "that" | "would"
                    | "break" | "change" | "about" | "how"
            );
            if skip {
                continue;
            }

            match tools::run_tool(&ctx, "graph_search", token) {
                Ok(r) => {
                    tool_traces.push(format!(
                        "TOOL graph_search {} -> {} bytes",
                        token,
                        r.output.len()
                    ));
                    if !r.output.contains("No symbols matching") {
                        sections.push(format!("## Graph search: `{}`\n{}\n", token, r.output));
                        // Explore first hit-ish: also run explore on the token
                        if let Ok(ex) = tools::run_tool(&ctx, "graph_explore", token) {
                            tool_traces.push(format!(
                                "TOOL graph_explore {} -> {} bytes",
                                token,
                                ex.output.len()
                            ));
                            if !ex.output.contains("not found") {
                                sections.push(format!(
                                    "## Explore: `{}`\n{}\n",
                                    token, ex.output
                                ));
                            }
                        }
                        searched += 1;
                    }
                }
                Err(e) => {
                    sections.push(format!("## Graph search: `{}`\n(error: {})\n", token, e));
                }
            }
        }

        if searched == 0 {
            sections.push(
                "## Graph\nNo confident symbol matches. Try `nexus graph search <name>` or reindex.\n"
                    .into(),
            );
        }

        sections.push(
            "\n_(Generated offline without an LLM. Use `nexus ask` with NEXUS_API_KEY for model answers.)_\n"
                .into(),
        );

        Ok(AgentReply {
            text: sections.join("\n"),
            tool_traces,
        })
    }
}

fn extract_identifiers(question: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in question.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == ':' {
            cur.push(ch);
        } else if !cur.is_empty() {
            // Prefer last segment of Foo::bar or a::b
            let token = cur
                .rsplit("::")
                .next()
                .unwrap_or(&cur)
                .to_string();
            out.push(token);
            cur.clear();
        }
    }
    if !cur.is_empty() {
        let token = cur.rsplit("::").next().unwrap_or(&cur).to_string();
        out.push(token);
    }
    out
}

