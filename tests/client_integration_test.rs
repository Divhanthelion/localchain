//! Integration tests for the HTTP client
//!
//! These tests verify the LmStudioClient works correctly with a mock HTTP server.

mod common;

use common::mock_server::{MockLmStudio, create_simple_prompt};
use common::init_test_tracing;
use wiremock::{Mock, ResponseTemplate, matchers::{method, path}};
use serde_json::json;

use localchain::cognitive::{LmStudioClient, ChatMessage, ChatCompletionRequest};

#[tokio::test]
async fn test_basic_completion() {
    init_test_tracing();

    // Start mock server
    let mock = MockLmStudio::start().await;
    
    // Set up mock response
    mock.mock_chat_completion("Hello, test user!").await;

    // Create client pointing to mock server
    let client = LmStudioClient::with_port(mock.port());

    // Make request
    let request = create_simple_prompt("test-model", "Hello!");
    let response = client.complete(request).await;

    assert!(response.is_ok());
    let completion = response.unwrap();
    assert_eq!(completion.choices[0].message.content, "Hello, test user!");
}

#[tokio::test]
async fn test_prompt_helper() {
    init_test_tracing();

    let mock = MockLmStudio::start().await;
    mock.mock_chat_completion("The capital of France is Paris.").await;

    let client = LmStudioClient::with_port(mock.port());

    let result = client.prompt(
        "test-model",
        "You are a helpful geography teacher.",
        "What is the capital of France?",
    ).await;

    assert!(result.is_ok());
    assert_eq!(result.unwrap(), "The capital of France is Paris.");
}

#[tokio::test]
async fn test_streaming_completion() {
    init_test_tracing();

    let mock = MockLmStudio::start().await;
    
    // Set up streaming response with tokens
    let tokens = vec!["Hello", ",", " world", "!"];
    mock.mock_streaming_completion(tokens).await;

    let client = LmStudioClient::with_port(mock.port());

    let request = ChatCompletionRequest::new(
        "test-model",
        vec![ChatMessage::user("Say hello")],
    );

    let mut rx = client.complete_stream(request).await.unwrap();
    
    let mut received_tokens = Vec::new();
    while let Some(event) = rx.recv().await {
        match event {
            localchain::cognitive::StreamEvent::Token(token) => {
                received_tokens.push(token);
            }
            localchain::cognitive::StreamEvent::Done => break,
            localchain::cognitive::StreamEvent::Error(e) => {
                panic!("Unexpected error: {}", e);
            }
        }
    }

    assert_eq!(received_tokens, vec!["Hello", ",", " world", "!"]);
}

#[tokio::test]
async fn test_api_error_handling() {
    init_test_tracing();

    let mock = MockLmStudio::start().await;
    
    // Set up error response
    mock.mock_error(500, "Internal server error").await;

    let client = LmStudioClient::with_port(mock.port());

    let request = create_simple_prompt("test-model", "This will fail");
    let result = client.complete(request).await;

    assert!(result.is_err());
    let error = result.unwrap_err().to_string();
    assert!(error.contains("500") || error.contains("Internal server error"));
}

#[tokio::test]
async fn test_api_error_404() {
    init_test_tracing();

    let mock = MockLmStudio::start().await;
    mock.mock_error(404, "Model not found").await;

    let client = LmStudioClient::with_port(mock.port());

    let request = create_simple_prompt("nonexistent-model", "Test");
    let result = client.complete(request).await;

    assert!(result.is_err());
    let error = result.unwrap_err().to_string();
    assert!(error.contains("404") || error.contains("not found"));
}

#[tokio::test]
async fn test_request_with_temperature() {
    init_test_tracing();

    let mock = MockLmStudio::start().await;
    mock.mock_chat_completion("Creative response").await;

    let client = LmStudioClient::with_port(mock.port());

    let request = ChatCompletionRequest::new(
        "test-model",
        vec![ChatMessage::user("Be creative")],
    ).with_temperature(0.9);

    let result = client.complete(request).await;
    assert!(result.is_ok());
}

#[tokio::test]
async fn test_request_with_max_tokens() {
    init_test_tracing();

    let mock = MockLmStudio::start().await;
    mock.mock_chat_completion("Short").await;

    let client = LmStudioClient::with_port(mock.port());

    let request = ChatCompletionRequest::new(
        "test-model",
        vec![ChatMessage::user("Keep it short")],
    ).with_max_tokens(10);

    let result = client.complete(request).await;
    assert!(result.is_ok());
}

#[tokio::test]
async fn test_complete_text_helper() {
    init_test_tracing();

    let mock = MockLmStudio::start().await;
    mock.mock_chat_completion("Just the text").await;

    let client = LmStudioClient::with_port(mock.port());

    let request = create_simple_prompt("test-model", "Simple question");
    let result = client.complete_text(request).await;

    assert!(result.is_ok());
    assert_eq!(result.unwrap(), "Just the text");
}

#[tokio::test]
async fn test_empty_choices_handling() {
    init_test_tracing();

    let mock = MockLmStudio::start().await;
    
    // Mock a response with empty choices
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({
                "id": "chatcmpl-test",
                "object": "chat.completion",
                "created": 1704067200,
                "model": "test-model",
                "choices": [],
            })),
        )
        .mount(mock.inner())
        .await;

    let client = LmStudioClient::with_port(mock.port());

    let request = create_simple_prompt("test-model", "Test");
    let result = client.complete_text(request).await;

    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("No completion choices"));
}

#[tokio::test]
async fn test_multiple_messages() {
    init_test_tracing();

    let mock = MockLmStudio::start().await;
    mock.mock_chat_completion("Response considering conversation history").await;

    let client = LmStudioClient::with_port(mock.port());

    let request = ChatCompletionRequest::new(
        "test-model",
        vec![
            ChatMessage::system("You are a helpful assistant."),
            ChatMessage::user("What is 2+2?"),
            ChatMessage::assistant("2+2 equals 4."),
            ChatMessage::user("What about 4+4?"),
        ],
    );

    let result = client.complete(request).await;
    assert!(result.is_ok());
}

#[tokio::test]
async fn test_client_clone() {
    init_test_tracing();

    let mock = MockLmStudio::start().await;
    mock.mock_chat_completion("Cloned client works").await;

    let client = LmStudioClient::with_port(mock.port());
    let cloned_client = client.clone();

    // Both clients should work
    let request1 = create_simple_prompt("test-model", "Test 1");
    let request2 = create_simple_prompt("test-model", "Test 2");

    // Set up another mock for the second request
    mock.mock_chat_completion("Second response").await;

    let result1 = client.complete(request1).await;
    let result2 = cloned_client.complete(request2).await;

    assert!(result1.is_ok());
    assert!(result2.is_ok());
}
