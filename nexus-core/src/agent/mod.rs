//! Nexus Agent: provider-agnostic assistant that uses code graph + memory tools.

pub mod provider;
pub mod session;
pub mod tools;

pub use provider::{ChatMessage, ChatProvider, OpenAiCompat, ProviderConfig, Role};
pub use session::{AgentReply, AgentSession, OfflineAgentSession};
pub use tools::{ToolContext, ToolResult, available_tools, run_tool};
