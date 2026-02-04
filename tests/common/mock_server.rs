//! Wiremock-based HTTP server for mocking LM Studio API

use wiremock::{
    matchers::{method, path},
    Mock, MockServer, ResponseTemplate,
};
use serde_json::json;
use localchain::cognitive::{
    ChatCompletionRequest, ChatMessage,
};

/// Mock LM Studio HTTP API server
pub struct MockLmStudio {
    server: MockServer,
}

impl MockLmStudio {
    /// Start a new mock server
    pub async fn start() -> Self {
        let server = MockServer::start().await;
        Self { server }
    }

    /// Get the base URL for the mock server
    pub fn base_url(&self) -> String {
        format!("{}/v1", self.server.uri())
    }

    /// Get the server port
    pub fn port(&self) -> u16 {
        self.server.address().port()
    }

    /// Get a reference to the underlying MockServer for custom mocks
    pub fn inner(&self) -> &MockServer {
        &self.server
    }

    /// Mock the models endpoint (GET /v1/models)
    pub async fn mock_models_endpoint(&self, models: Vec<serde_json::Value>) {
        Mock::given(method("GET"))
            .and(path("/v1/models"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "object": "list",
                "data": models,
            })))
            .mount(&self.server)
            .await;
    }

    /// Mock a simple non-streaming chat completion
    pub async fn mock_chat_completion(&self, response_text: &str) {
        let response = json!({
            "id": "chatcmpl-test",
            "object": "chat.completion",
            "created": 1704067200,
            "model": "test-model",
            "choices": [
                {
                    "index": 0,
                    "message": {
                        "role": "assistant",
                        "content": response_text,
                    },
                    "finish_reason": "stop",
                }
            ],
            "usage": {
                "prompt_tokens": 10,
                "completion_tokens": 20,
                "total_tokens": 30,
            }
        });

        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(response))
            .mount(&self.server)
            .await;
    }

    /// Mock a chat completion with specific request validation
    pub async fn mock_chat_completion_with_matcher<F>(
        &self,
        request_matcher: F,
        response_text: &str,
    ) where
        F: wiremock::Match + Send + Sync + 'static,
    {
        let response = json!({
            "id": "chatcmpl-test",
            "object": "chat.completion",
            "created": 1704067200,
            "model": "test-model",
            "choices": [
                {
                    "index": 0,
                    "message": {
                        "role": "assistant",
                        "content": response_text,
                    },
                    "finish_reason": "stop",
                }
            ],
            "usage": {
                "prompt_tokens": 10,
                "completion_tokens": 20,
                "total_tokens": 30,
            }
        });

        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .and(request_matcher)
            .respond_with(ResponseTemplate::new(200).set_body_json(response))
            .mount(&self.server)
            .await;
    }

    /// Mock a streaming chat completion with SSE
    pub async fn mock_streaming_completion(&self, tokens: Vec<&str>) {
        let mut body = String::new();
        
        for (_i, token) in tokens.iter().enumerate() {
            let chunk = json!({
                "id": "chatcmpl-test",
                "object": "chat.completion.chunk",
                "created": 1704067200,
                "model": "test-model",
                "choices": [
                    {
                        "index": 0,
                        "delta": {
                            "content": token,
                        },
                        "finish_reason": null,
                    }
                ]
            });
            body.push_str(&format!("data: {}\n\n", chunk));
        }
        
        // Add the final [DONE] message
        body.push_str("data: [DONE]\n\n");

        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "text/event-stream")
                    .set_body_string(body),
            )
            .mount(&self.server)
            .await;
    }

    /// Mock an API error response
    pub async fn mock_error(&self, status_code: u16, error_message: &str) {
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(
                ResponseTemplate::new(status_code).set_body_json(json!({
                    "error": {
                        "message": error_message,
                        "type": "api_error",
                        "code": status_code,
                    }
                })),
            )
            .mount(&self.server)
            .await;
    }

    /// Mock a server timeout (slow response)
    pub async fn mock_timeout(&self, delay_ms: u64) {
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_delay(std::time::Duration::from_millis(delay_ms)),
            )
            .mount(&self.server)
            .await;
    }
}

/// Builder for creating complex mock responses
pub struct MockResponseBuilder {
    response: serde_json::Value,
}

impl MockResponseBuilder {
    pub fn new(content: &str) -> Self {
        Self {
            response: json!({
                "id": "chatcmpl-test",
                "object": "chat.completion",
                "created": 1704067200,
                "model": "test-model",
                "choices": [
                    {
                        "index": 0,
                        "message": {
                            "role": "assistant",
                            "content": content,
                        },
                        "finish_reason": "stop",
                    }
                ],
            }),
        }
    }

    pub fn with_usage(mut self, prompt: u32, completion: u32) -> Self {
        self.response["usage"] = json!({
            "prompt_tokens": prompt,
            "completion_tokens": completion,
            "total_tokens": prompt + completion,
        });
        self
    }

    pub fn with_model(mut self, model: &str) -> Self {
        self.response["model"] = json!(model);
        self
    }

    pub fn build(self) -> serde_json::Value {
        self.response
    }
}

/// Helper to create a standard test chat completion request
pub fn create_test_request(model: &str, messages: Vec<ChatMessage>) -> ChatCompletionRequest {
    ChatCompletionRequest::new(model, messages)
}

/// Helper to create a simple user message request
pub fn create_simple_prompt(model: &str, prompt: &str) -> ChatCompletionRequest {
    ChatCompletionRequest::new(
        model,
        vec![
            ChatMessage::system("You are a helpful assistant."),
            ChatMessage::user(prompt),
        ],
    )
}
