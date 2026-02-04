//! Server-Sent Events (SSE) streaming support

use anyhow::{Context, Result};
use futures::StreamExt;
use tokio::sync::mpsc;

use crate::cognitive::types::*;
use crate::cognitive::client::LmStudioClient;

/// Token received from streaming response
#[derive(Debug, Clone)]
pub enum StreamEvent {
    Token(String),
    Done,
    Error(String),
}

impl LmStudioClient {
    /// Send a streaming completion request
    /// Returns a channel receiver for tokens
    pub async fn complete_stream(
        &self,
        mut request: ChatCompletionRequest,
    ) -> Result<mpsc::Receiver<StreamEvent>> {
        request.stream = Some(true);

        let url = self.streaming_url();
        let (tx, rx) = mpsc::channel(100);

        let response = self.reqwest_client()
            .post(&url)
            .json(&request)
            .send()
            .await
            .context("Failed to send streaming request")?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            anyhow::bail!("API error ({}): {}", status, body);
        }

        // Spawn task to process SSE stream
        tokio::spawn(async move {
            let mut stream = response.bytes_stream();
            let mut buffer = String::new();

            while let Some(chunk_result) = stream.next().await {
                match chunk_result {
                    Ok(bytes) => {
                        buffer.push_str(&String::from_utf8_lossy(&bytes));

                        // Process complete SSE events
                        while let Some(pos) = buffer.find("\n\n") {
                            let event = buffer[..pos].to_string();
                            buffer = buffer[pos + 2..].to_string();

                            if let Some(data) = event.strip_prefix("data: ") {
                                if data.trim() == "[DONE]" {
                                    let _ = tx.send(StreamEvent::Done).await;
                                    return;
                                }

                                match serde_json::from_str::<ChatCompletionChunk>(data) {
                                    Ok(chunk) => {
                                        for choice in chunk.choices {
                                            if let Some(content) = choice.delta.content {
                                                let _ = tx.send(StreamEvent::Token(content)).await;
                                            }
                                            if choice.finish_reason.is_some() {
                                                let _ = tx.send(StreamEvent::Done).await;
                                                return;
                                            }
                                        }
                                    }
                                    Err(e) => {
                                        tracing::warn!("Failed to parse chunk: {}", e);
                                    }
                                }
                            }
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(StreamEvent::Error(e.to_string())).await;
                        return;
                    }
                }
            }

            let _ = tx.send(StreamEvent::Done).await;
        });

        Ok(rx)
    }
}
