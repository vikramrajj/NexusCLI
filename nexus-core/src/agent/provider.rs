//! Chat provider abstraction and OpenAI-compatible HTTP client.

use serde::{Deserialize, Serialize};

use crate::error::NexusError;

/// Role of a chat message.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

/// One message in a multi-turn conversation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: Role,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

impl ChatMessage {
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: Role::System,
            content: content.into(),
            name: None,
            tool_call_id: None,
        }
    }

    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            content: content.into(),
            name: None,
            tool_call_id: None,
        }
    }

    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: Role::Assistant,
            content: content.into(),
            name: None,
            tool_call_id: None,
        }
    }

    pub fn tool(name: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: Role::Tool,
            content: content.into(),
            name: Some(name.into()),
            tool_call_id: None,
        }
    }
}

/// Configuration for an OpenAI-compatible endpoint.
#[derive(Debug, Clone)]
pub struct ProviderConfig {
    pub api_key: String,
    pub base_url: String,
    pub model: String,
}

impl ProviderConfig {
    /// Build config from environment variables.
    ///
    /// - `NEXUS_API_KEY` (required)
    /// - `NEXUS_BASE_URL` (default `https://api.openai.com/v1`)
    /// - `NEXUS_MODEL` (default `gpt-4o-mini`)
    pub fn from_env() -> Result<Self, NexusError> {
        let api_key = std::env::var("NEXUS_API_KEY").map_err(|_| {
            NexusError::History(
                "NEXUS_API_KEY is not set. Export it to use the agent.".into(),
            )
        })?;
        let base_url = std::env::var("NEXUS_BASE_URL")
            .unwrap_or_else(|_| "https://api.openai.com/v1".into());
        let model = std::env::var("NEXUS_MODEL").unwrap_or_else(|_| "gpt-4o-mini".into());
        Ok(Self {
            api_key,
            base_url,
            model,
        })
    }
}

/// Abstraction over chat completion backends.
pub trait ChatProvider: Send + Sync {
    fn complete(&self, messages: &[ChatMessage]) -> Result<String, NexusError>;
}

/// OpenAI-compatible chat completions client (blocking).
pub struct OpenAiCompat {
    config: ProviderConfig,
    client: reqwest::blocking::Client,
}

impl OpenAiCompat {
    pub fn new(config: ProviderConfig) -> Result<Self, NexusError> {
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(120))
            .build()
            .map_err(|e| NexusError::History(format!("http client: {}", e)))?;
        Ok(Self { config, client })
    }
}

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: Vec<ApiMessage<'a>>,
}

#[derive(Serialize)]
struct ApiMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
struct Choice {
    message: ChoiceMessage,
}

#[derive(Deserialize)]
struct ChoiceMessage {
    content: Option<String>,
}

impl ChatProvider for OpenAiCompat {
    fn complete(&self, messages: &[ChatMessage]) -> Result<String, NexusError> {
        let api_messages: Vec<ApiMessage> = messages
            .iter()
            .map(|m| ApiMessage {
                role: match m.role {
                    Role::System => "system",
                    Role::User => "user",
                    Role::Assistant => "assistant",
                    Role::Tool => "user", // fold tool results into user for max compat
                },
                content: &m.content,
            })
            .collect();

        let url = format!(
            "{}/chat/completions",
            self.config.base_url.trim_end_matches('/')
        );
        let body = ChatRequest {
            model: &self.config.model,
            messages: api_messages,
        };

        let resp = self
            .client
            .post(&url)
            .bearer_auth(&self.config.api_key)
            .json(&body)
            .send()
            .map_err(|e| NexusError::History(format!("agent request failed: {}", e)))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().unwrap_or_default();
            return Err(NexusError::History(format!(
                "agent HTTP {}: {}",
                status, text
            )));
        }

        let parsed: ChatResponse = resp
            .json()
            .map_err(|e| NexusError::History(format!("agent response parse: {}", e)))?;

        parsed
            .choices
            .first()
            .and_then(|c| c.message.content.clone())
            .ok_or_else(|| NexusError::History("empty agent response".into()))
    }
}

/// Offline provider used in tests: echoes a fixed reply or runs a callback.
pub struct MockProvider {
    pub reply: String,
}

impl ChatProvider for MockProvider {
    fn complete(&self, messages: &[ChatMessage]) -> Result<String, NexusError> {
        let last = messages
            .last()
            .map(|m| m.content.as_str())
            .unwrap_or("");
        Ok(format!("{}\n\n(context: {} chars)", self.reply, last.len()))
    }
}
