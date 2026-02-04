//! HTTP client for LM Studio API

use anyhow::{Context, Result};
use crate::cognitive::types::*;
use crate::infrastructure::server::api_base_url;

/// Client for LM Studio's OpenAI-compatible API
#[derive(Clone)]
pub struct LmStudioClient {
    client: reqwest::Client,
    base_url: String,
}

impl LmStudioClient {
    /// Create a new client with default port (1234)
    pub fn new() -> Self {
        Self::with_port(1234)
    }

    /// Create a new client with custom port
    pub fn with_port(port: u16) -> Self {
        Self {
            client: reqwest::Client::new(),
            base_url: api_base_url(port),
        }
    }

    /// Send a chat completion request (non-streaming)
    pub async fn complete(&self, request: ChatCompletionRequest) -> Result<ChatCompletionResponse> {
        let url = format!("{}/chat/completions", self.base_url);

        let response = self.client
            .post(&url)
            .json(&request)
            .send()
            .await
            .context("Failed to send completion request")?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            anyhow::bail!("API error ({}): {}", status, body);
        }

        response
            .json()
            .await
            .context("Failed to parse completion response")
    }

    /// Send a chat completion request and return just the text
    pub async fn complete_text(&self, request: ChatCompletionRequest) -> Result<String> {
        let response = self.complete(request).await?;

        response.choices
            .into_iter()
            .next()
            .map(|c| c.message.content)
            .ok_or_else(|| anyhow::anyhow!("No completion choices returned"))
    }

    /// Simple completion with just a prompt
    pub async fn prompt(&self, model: &str, system: &str, user: &str) -> Result<String> {
        let messages = vec![
            ChatMessage::system(system),
            ChatMessage::user(user),
        ];

        let request = ChatCompletionRequest::new(model, messages);
        self.complete_text(request).await
    }

    /// Get the streaming URL
    pub fn streaming_url(&self) -> String {
        format!("{}/chat/completions", self.base_url)
    }

    /// Get the underlying reqwest client for streaming
    pub fn reqwest_client(&self) -> &reqwest::Client {
        &self.client
    }
}

impl Default for LmStudioClient {
    fn default() -> Self {
        Self::new()
    }
}
