//! Multi-turn agent session with a simple tool loop.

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
            // Nudge the model to answer with tool data.
            messages.push(ChatMessage::user(
                "Using the tool results above, answer the original question.",
            ));
        }

        // Final completion without further tools.
        let text = self.provider.complete(&messages)?;
        Ok(AgentReply { text, tool_traces })
    }
}
