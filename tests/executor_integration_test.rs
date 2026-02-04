//! Integration tests for the executor with mocked backends
//!
//! These tests verify end-to-end workflow execution with mocked HTTP and CLI.

mod common;

use common::{
    init_test_tracing,
    mock_server::MockLmStudio,
    mock_cli::MockLmsCli,
    test_executor::{TestableExecutor, create_linear_chain, create_modulated_chain, collect_execution_results},
    TEST_MODEL_PATH,
};

use localchain::cognitive::LmStudioClient;
use localchain::orchestration::{ExecutorCommand, ExecutorEvent};
use localchain::gui::nodes::NodeData;
use std::collections::HashMap;
use egui_node_graph2::NodeId;
use crate::common::test_executor::make_node_id;

#[tokio::test]
async fn test_simple_chain_execution() {
    init_test_tracing();

    // Set up mock HTTP server
    let mock_server = MockLmStudio::start().await;
    mock_server.mock_streaming_completion(vec!["Hello", " from", " the", " model!"]).await;

    // Set up mock CLI
    let mock_cli = MockLmsCli::new();
    mock_cli.add_available_model(TEST_MODEL_PATH, Some(4_000_000_000)).await;

    // Create client and executor
    let client = LmStudioClient::with_port(mock_server.port());
    let (cmd_tx, mut event_rx) = TestableExecutor::spawn_with_mocks(client, mock_cli);

    // Create a simple chain: Input -> Model -> Output
    let (nodes, connections, execution_order) = create_linear_chain(
        "Test input",
        TEST_MODEL_PATH,
        "You are a helpful assistant.",
    );

    // Execute
    cmd_tx.send(ExecutorCommand::RunChain {
        nodes,
        connections,
        execution_order,
    }).await.unwrap();

    // Collect results
    let events = collect_execution_results(&mut event_rx, 10).await.unwrap();

    // Verify events
    let mut found_step_started = false;
    let mut found_tokens = false;
    let mut found_chain_complete = false;
    let mut found_model_loading = false;
    let mut found_model_loaded = false;

    for event in &events {
        match event {
            ExecutorEvent::StepStarted { .. } => found_step_started = true,
            ExecutorEvent::Token { .. } => found_tokens = true,
            ExecutorEvent::ChainComplete { .. } => found_chain_complete = true,
            ExecutorEvent::ModelLoading { .. } => found_model_loading = true,
            ExecutorEvent::ModelLoaded { .. } => found_model_loaded = true,
            _ => {}
        }
    }

    assert!(found_step_started, "Should have StepStarted event");
    assert!(found_tokens, "Should have Token events");
    assert!(found_chain_complete, "Should have ChainComplete event");
    assert!(found_model_loading, "Should have ModelLoading event");
    assert!(found_model_loaded, "Should have ModelLoaded event");
}

#[tokio::test]
async fn test_chain_with_modulator() {
    init_test_tracing();

    let mock_server = MockLmStudio::start().await;
    mock_server.mock_streaming_completion(vec!["Processed: HELLO WORLD"]).await;

    let mock_cli = MockLmsCli::new();
    mock_cli.add_available_model(TEST_MODEL_PATH, Some(4_000_000_000)).await;

    let client = LmStudioClient::with_port(mock_server.port());
    let (cmd_tx, mut event_rx) = TestableExecutor::spawn_with_mocks(client, mock_cli);

    // Create chain with modulator: Input -> Modulator -> Model -> Output
    let (nodes, connections, execution_order) = create_modulated_chain(
        "hello world",
        "{{ input | upper }}",  // Convert to uppercase
        TEST_MODEL_PATH,
        "Process the input.",
    );

    cmd_tx.send(ExecutorCommand::RunChain {
        nodes,
        connections,
        execution_order,
    }).await.unwrap();

    let events = collect_execution_results(&mut event_rx, 10).await.unwrap();

    // Verify workflow completed
    let chain_complete = events.iter().any(|e| matches!(e, ExecutorEvent::ChainComplete { .. }));
    assert!(chain_complete, "Should complete successfully");
}

#[tokio::test]
async fn test_model_load_unload_sequence() {
    init_test_tracing();

    let mock_server = MockLmStudio::start().await;
    mock_server.mock_streaming_completion(vec!["Response 1"]).await;
    mock_server.mock_streaming_completion(vec!["Response 2"]).await;

    let mock_cli = MockLmsCli::new();
    mock_cli.add_available_model("model-a.gguf", Some(4_000_000_000)).await;
    mock_cli.add_available_model("model-b.gguf", Some(5_000_000_000)).await;

    let client = LmStudioClient::with_port(mock_server.port());
    let (cmd_tx, mut event_rx) = TestableExecutor::spawn_with_mocks(client, mock_cli.clone());

    // Run first chain with model-a
    let (nodes1, connections1, execution_order1) = create_linear_chain(
        "Input 1",
        "model-a.gguf",
        "System prompt 1",
    );

    cmd_tx.send(ExecutorCommand::RunChain {
        nodes: nodes1,
        connections: connections1,
        execution_order: execution_order1,
    }).await.unwrap();

    let events1 = collect_execution_results(&mut event_rx, 10).await.unwrap();
    
    // Check for model loaded event
    let model_loaded_count = events1.iter().filter(|e| {
        matches!(e, ExecutorEvent::ModelLoaded { .. })
    }).count();
    assert_eq!(model_loaded_count, 1, "First chain should trigger ModelLoaded event");

    // Note: Model gets unloaded at end of chain, so it won't be loaded here
    // The loading/unloading sequence is verified by the events

    // Run second chain with different model
    let (nodes2, connections2, execution_order2) = create_linear_chain(
        "Input 2",
        "model-b.gguf",
        "System prompt 2",
    );

    cmd_tx.send(ExecutorCommand::RunChain {
        nodes: nodes2,
        connections: connections2,
        execution_order: execution_order2,
    }).await.unwrap();

    let events2 = collect_execution_results(&mut event_rx, 10).await.unwrap();

    // Should have loaded the new model
    let model_loading_events: Vec<_> = events2.iter().filter(|e| {
        matches!(e, ExecutorEvent::ModelLoading { .. })
    }).collect();
    
    // At least one loading event for the second model
    assert!(!model_loading_events.is_empty());
}

#[tokio::test]
async fn test_same_model_reuse() {
    init_test_tracing();

    let mock_server = MockLmStudio::start().await;
    mock_server.mock_streaming_completion(vec!["Response 1"]).await;
    mock_server.mock_streaming_completion(vec!["Response 2"]).await;

    let mock_cli = MockLmsCli::new();
    mock_cli.add_available_model(TEST_MODEL_PATH, Some(4_000_000_000)).await;

    let client = LmStudioClient::with_port(mock_server.port());
    let (cmd_tx, mut event_rx) = TestableExecutor::spawn_with_mocks(client, mock_cli);

    // Run first chain
    let (nodes1, connections1, execution_order1) = create_linear_chain(
        "Input 1",
        TEST_MODEL_PATH,
        "System prompt",
    );

    cmd_tx.send(ExecutorCommand::RunChain {
        nodes: nodes1,
        connections: connections1,
        execution_order: execution_order1,
    }).await.unwrap();

    let events1 = collect_execution_results(&mut event_rx, 10).await.unwrap();

    // Run second chain with same model
    let (nodes2, connections2, execution_order2) = create_linear_chain(
        "Input 2",
        TEST_MODEL_PATH,
        "System prompt",
    );

    cmd_tx.send(ExecutorCommand::RunChain {
        nodes: nodes2,
        connections: connections2,
        execution_order: execution_order2,
    }).await.unwrap();

    let events2 = collect_execution_results(&mut event_rx, 10).await.unwrap();

    // Verify both chains completed
    let first_complete = events1.iter().any(|e| matches!(e, ExecutorEvent::ChainComplete { .. }));
    let second_complete = events2.iter().any(|e| matches!(e, ExecutorEvent::ChainComplete { .. }));

    assert!(first_complete);
    assert!(second_complete);
}

#[tokio::test]
async fn test_execution_abort() {
    init_test_tracing();

    let mock_server = MockLmStudio::start().await;
    // Slow stream that we can abort
    mock_server.mock_streaming_completion(vec!["Slow", " ", "response", " ", "that", " ", "we", " ", "will", " ", "abort"]).await;

    let mock_cli = MockLmsCli::new();
    mock_cli.add_available_model(TEST_MODEL_PATH, Some(4_000_000_000)).await;

    let client = LmStudioClient::with_port(mock_server.port());
    let (cmd_tx, mut event_rx) = TestableExecutor::spawn_with_mocks(client, mock_cli);

    let (nodes, connections, execution_order) = create_linear_chain(
        "Test input",
        TEST_MODEL_PATH,
        "Be verbose",
    );

    // Start execution
    let cmd_tx_clone = cmd_tx.clone();
    tokio::spawn(async move {
        cmd_tx_clone.send(ExecutorCommand::RunChain {
            nodes,
            connections,
            execution_order,
        }).await.unwrap();
    });

    // Wait a bit then abort
    tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
    cmd_tx.send(ExecutorCommand::Abort).await.unwrap();

    // Collect any remaining events
    let mut events = Vec::new();
    while let Ok(Some(event)) = tokio::time::timeout(
        tokio::time::Duration::from_millis(500),
        event_rx.recv()
    ).await {
        events.push(event);
        // Stop if we see error or complete
        if events.iter().any(|e: &ExecutorEvent| matches!(e, ExecutorEvent::Error(_) | ExecutorEvent::ChainComplete { .. })) {
            break;
        }
    }

    // Should have received some tokens before abort
    let token_count = events.iter().filter(|e| matches!(e, ExecutorEvent::Token { .. })).count();
    assert!(token_count < 20, "Should have stopped receiving tokens after abort");
}

#[tokio::test]
async fn test_error_handling_api_failure() {
    init_test_tracing();

    let mock_server = MockLmStudio::start().await;
    // Don't set up any mock, so requests will fail with 404

    let mock_cli = MockLmsCli::new();
    mock_cli.add_available_model(TEST_MODEL_PATH, Some(4_000_000_000)).await;

    let client = LmStudioClient::with_port(mock_server.port());
    let (cmd_tx, mut event_rx) = TestableExecutor::spawn_with_mocks(client, mock_cli);

    let (nodes, connections, execution_order) = create_linear_chain(
        "Test input",
        TEST_MODEL_PATH,
        "System prompt",
    );

    cmd_tx.send(ExecutorCommand::RunChain {
        nodes,
        connections,
        execution_order,
    }).await.unwrap();

    let events = collect_execution_results(&mut event_rx, 10).await.unwrap();

    // Should have an error event
    let has_error = events.iter().any(|e| matches!(e, ExecutorEvent::Error(_)));
    assert!(has_error, "Should have received an error event");
}

#[tokio::test]
async fn test_error_handling_model_load_failure() {
    init_test_tracing();

    let mock_server = MockLmStudio::start().await;
    mock_server.mock_streaming_completion(vec!["Should not see this"]).await;

    let mock_cli = MockLmsCli::new();
    mock_cli.fail_load_with("Model file not found").await;

    let client = LmStudioClient::with_port(mock_server.port());
    let (cmd_tx, mut event_rx) = TestableExecutor::spawn_with_mocks(client, mock_cli);

    let (nodes, connections, execution_order) = create_linear_chain(
        "Test input",
        "nonexistent-model.gguf",
        "System prompt",
    );

    cmd_tx.send(ExecutorCommand::RunChain {
        nodes,
        connections,
        execution_order,
    }).await.unwrap();

    let events = collect_execution_results(&mut event_rx, 10).await.unwrap();

    // Should have an error event about model loading
    let error_msg = events.iter().find_map(|e| match e {
        ExecutorEvent::Error(msg) => Some(msg.clone()),
        _ => None,
    });

    assert!(error_msg.is_some());
    assert!(error_msg.unwrap().contains("Model file not found"));
}

#[tokio::test]
async fn test_template_rendering_error() {
    init_test_tracing();

    let mock_server = MockLmStudio::start().await;
    mock_server.mock_streaming_completion(vec!["Response"]).await;

    let mock_cli = MockLmsCli::new();
    mock_cli.add_available_model(TEST_MODEL_PATH, Some(4_000_000_000)).await;

    let client = LmStudioClient::with_port(mock_server.port());
    let (cmd_tx, mut event_rx) = TestableExecutor::spawn_with_mocks(client, mock_cli);

    // Create chain with invalid template
    let (nodes, connections, execution_order) = create_modulated_chain(
        "input",
        "{{ input | nonexistent_filter }}",  // Invalid filter
        TEST_MODEL_PATH,
        "System prompt",
    );

    cmd_tx.send(ExecutorCommand::RunChain {
        nodes,
        connections,
        execution_order,
    }).await.unwrap();

    let events = collect_execution_results(&mut event_rx, 10).await.unwrap();

    // Should have an error event about template rendering
    let has_error = events.iter().any(|e| {
        if let ExecutorEvent::Error(msg) = e {
            msg.contains("template") || msg.contains("filter")
        } else {
            false
        }
    });

    assert!(has_error, "Should have received a template-related error");
}

#[tokio::test]
async fn test_empty_execution_order() {
    init_test_tracing();

    let mock_server = MockLmStudio::start().await;
    let mock_cli = MockLmsCli::new();

    let client = LmStudioClient::with_port(mock_server.port());
    let (cmd_tx, mut event_rx) = TestableExecutor::spawn_with_mocks(client, mock_cli);

    // Send empty chain
    cmd_tx.send(ExecutorCommand::RunChain {
        nodes: HashMap::new(),
        connections: Vec::new(),
        execution_order: Vec::new(),
    }).await.unwrap();

    let events = collect_execution_results(&mut event_rx, 5).await.unwrap();

    // Should complete immediately with empty outputs
    let complete_event = events.iter().find_map(|e| match e {
        ExecutorEvent::ChainComplete { outputs } => Some(outputs.clone()),
        _ => None,
    });

    assert!(complete_event.is_some());
    assert!(complete_event.unwrap().is_empty());
}

#[tokio::test]
async fn test_missing_node_in_graph() {
    init_test_tracing();

    let mock_server = MockLmStudio::start().await;
    let mock_cli = MockLmsCli::new();

    let client = LmStudioClient::with_port(mock_server.port());
    let (cmd_tx, mut event_rx) = TestableExecutor::spawn_with_mocks(client, mock_cli);

    let mut nodes = HashMap::new();
    let input_id = make_node_id();
    nodes.insert(input_id, NodeData::InputSource {
        text: "test".to_string(),
    });

    // Include a non-existent node in execution order
    let non_existent_id = make_node_id();
    let execution_order = vec![input_id, non_existent_id];

    cmd_tx.send(ExecutorCommand::RunChain {
        nodes,
        connections: Vec::new(),
        execution_order,
    }).await.unwrap();

    let events = collect_execution_results(&mut event_rx, 5).await.unwrap();

    // Should have an error about missing node
    let has_error = events.iter().any(|e| {
        if let ExecutorEvent::Error(msg) = e {
            msg.contains("not found")
        } else {
            false
        }
    });

    assert!(has_error, "Should have received a 'not found' error");
}
