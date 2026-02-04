//! End-to-end integration tests
//!
//! These tests exercise the full workflow from command to completion
//! using both HTTP and CLI mocks.

mod common;

use common::{
    init_test_tracing,
    mock_server::MockLmStudio,
    mock_cli::MockLmsCli,
    test_executor::{TestableExecutor, collect_execution_results, make_node_id, make_output_id, make_input_id},
    TEST_MODEL_PATH,
};

use localchain::cognitive::LmStudioClient;
use localchain::orchestration::{ExecutorCommand, ExecutorEvent};
use localchain::gui::nodes::NodeData;
use egui_node_graph2::{NodeId, InputId, OutputId};
use std::collections::HashMap;

/// Helper macro to create a connection tuple with correct types
macro_rules! conn {
    ($from:expr, $to:expr) => {
        (make_output_id(), make_input_id(), $from, $to)
    };
}

/// Helper to build a multi-step workflow
fn build_multi_step_workflow(
    initial_input: &str,
    model_path: &str,
) -> (HashMap<NodeId, NodeData>, Vec<(OutputId, InputId, NodeId, NodeId)>, Vec<NodeId>) {
    let mut nodes = HashMap::new();
    let mut connections = Vec::new();

    // Input node
    let input_id = make_node_id();
    nodes.insert(input_id, NodeData::InputSource {
        text: initial_input.to_string(),
    });

    // First model step - summarize
    let model1_id = make_node_id();
    nodes.insert(model1_id, NodeData::ModelStep {
        model_path: model_path.to_string(),
        system_prompt: "Summarize the input in one sentence.".to_string(),
        temperature: 0.5,
        context_length: 4096,
    });

    // Modulator - add prefix
    let modulator_id = make_node_id();
    nodes.insert(modulator_id, NodeData::Modulator {
        template: "Summary: {{ input }}".to_string(),
    });

    // Second model step - expand
    let model2_id = make_node_id();
    nodes.insert(model2_id, NodeData::ModelStep {
        model_path: model_path.to_string(),
        system_prompt: "Expand this summary into a paragraph.".to_string(),
        temperature: 0.7,
        context_length: 4096,
    });

    // Output node
    let output_id = make_node_id();
    nodes.insert(output_id, NodeData::OutputSink {
        result: String::new(),
    });

    // Create connections
    connections.push(conn!(input_id, model1_id));
    connections.push(conn!(model1_id, modulator_id));
    connections.push(conn!(modulator_id, model2_id));
    connections.push(conn!(model2_id, output_id));

    let execution_order = vec![input_id, model1_id, modulator_id, model2_id, output_id];

    (nodes, connections, execution_order)
}

#[tokio::test]
async fn test_full_workflow() {
    init_test_tracing();

    let mock_server = MockLmStudio::start().await;
    
    // Set up responses for multiple model calls
    mock_server.mock_streaming_completion(vec!["Input is about testing."]).await;
    mock_server.mock_streaming_completion(vec!["This is an expanded paragraph about testing."]).await;

    let mock_cli = MockLmsCli::new();
    mock_cli.add_available_model(TEST_MODEL_PATH, Some(4_000_000_000)).await;

    let client = LmStudioClient::with_port(mock_server.port());
    let (cmd_tx, mut event_rx) = TestableExecutor::spawn_with_mocks(client, mock_cli);

    let (nodes, connections, execution_order) = build_multi_step_workflow(
        "This is a test input for the workflow.",
        TEST_MODEL_PATH,
    );

    cmd_tx.send(ExecutorCommand::RunChain {
        nodes,
        connections,
        execution_order,
    }).await.unwrap();

    let events = collect_execution_results(&mut event_rx, 15).await.unwrap();

    // Verify workflow completed
    let chain_complete = events.iter().any(|e| matches!(e, ExecutorEvent::ChainComplete { .. }));
    assert!(chain_complete, "Workflow should complete");

    // Verify no errors
    let has_error = events.iter().any(|e| matches!(e, ExecutorEvent::Error(_)));
    assert!(!has_error, "Workflow should not have errors");

    // Verify we got tokens from both model steps
    let token_events: Vec<_> = events.iter().filter(|e| matches!(e, ExecutorEvent::Token { .. })).collect();
    assert!(!token_events.is_empty(), "Should have received tokens");

    // Verify model was loaded and unloaded
    let model_loaded = events.iter().any(|e| matches!(e, ExecutorEvent::ModelLoaded { .. }));
    assert!(model_loaded, "Model should be loaded");
}

#[tokio::test]
async fn test_workflow_with_branching() {
    init_test_tracing();

    let mock_server = MockLmStudio::start().await;
    
    // Multiple responses for parallel branches
    mock_server.mock_streaming_completion(vec!["Branch A result"]).await;
    mock_server.mock_streaming_completion(vec!["Branch B result"]).await;

    let mock_cli = MockLmsCli::new();
    mock_cli.add_available_model(TEST_MODEL_PATH, Some(4_000_000_000)).await;

    let client = LmStudioClient::with_port(mock_server.port());
    let (cmd_tx, mut event_rx) = TestableExecutor::spawn_with_mocks(client, mock_cli);

    let mut nodes = HashMap::new();
    let mut connections = Vec::new();

    // Input
    let input_id = make_node_id();
    nodes.insert(input_id, NodeData::InputSource {
        text: "Branching test".to_string(),
    });

    // Two parallel model steps
    let model_a_id = make_node_id();
    nodes.insert(model_a_id, NodeData::ModelStep {
        model_path: TEST_MODEL_PATH.to_string(),
        system_prompt: "Process A".to_string(),
        temperature: 0.7,
        context_length: 4096,
    });

    let model_b_id = make_node_id();
    nodes.insert(model_b_id, NodeData::ModelStep {
        model_path: TEST_MODEL_PATH.to_string(),
        system_prompt: "Process B".to_string(),
        temperature: 0.7,
        context_length: 4096,
    });

    // Output for A
    let output_a_id = make_node_id();
    nodes.insert(output_a_id, NodeData::OutputSink { result: String::new() });

    // Output for B
    let output_b_id = make_node_id();
    nodes.insert(output_b_id, NodeData::OutputSink { result: String::new() });

    // Connections
    connections.push(conn!(input_id, model_a_id));
    connections.push(conn!(model_a_id, output_a_id));
    connections.push(conn!(input_id, model_b_id));
    connections.push(conn!(model_b_id, output_b_id));

    // Execution order: input first, then models, then outputs
    let execution_order = vec![input_id, model_a_id, model_b_id, output_a_id, output_b_id];

    cmd_tx.send(ExecutorCommand::RunChain {
        nodes,
        connections,
        execution_order,
    }).await.unwrap();

    let events = collect_execution_results(&mut event_rx, 15).await.unwrap();

    let chain_complete = events.iter().any(|e| matches!(e, ExecutorEvent::ChainComplete { .. }));
    assert!(chain_complete);

    // Count step completions
    let step_completes: Vec<_> = events.iter().filter(|e| matches!(e, ExecutorEvent::StepComplete { .. })).collect();
    assert_eq!(step_completes.len(), 5, "Should have 5 step completions (input, 2 models, 2 outputs)");
}

#[tokio::test]
async fn test_recovery_after_error() {
    init_test_tracing();

    let mock_server = MockLmStudio::start().await;
    // First call will fail (no mock set up)
    
    let mock_cli = MockLmsCli::new();
    mock_cli.add_available_model(TEST_MODEL_PATH, Some(4_000_000_000)).await;

    let client = LmStudioClient::with_port(mock_server.port());
    let (cmd_tx, mut event_rx) = TestableExecutor::spawn_with_mocks(client, mock_cli.clone());

    // First execution - will fail
    let (nodes1, connections1, execution_order1) = build_multi_step_workflow(
        "Test input",
        TEST_MODEL_PATH,
    );

    cmd_tx.send(ExecutorCommand::RunChain {
        nodes: nodes1,
        connections: connections1,
        execution_order: execution_order1,
    }).await.unwrap();

    let events1 = collect_execution_results(&mut event_rx, 10).await.unwrap();
    
    // Should have an error
    let has_error = events1.iter().any(|e| matches!(e, ExecutorEvent::Error(_)));
    assert!(has_error, "First execution should fail");

    // Set up mock for second execution
    mock_server.mock_streaming_completion(vec!["Success!"]).await;
    mock_server.mock_streaming_completion(vec!["More success!"]).await;

    // Second execution - should succeed
    let (nodes2, connections2, execution_order2) = build_multi_step_workflow(
        "Test input 2",
        TEST_MODEL_PATH,
    );

    cmd_tx.send(ExecutorCommand::RunChain {
        nodes: nodes2,
        connections: connections2,
        execution_order: execution_order2,
    }).await.unwrap();

    let events2 = collect_execution_results(&mut event_rx, 10).await.unwrap();
    
    let chain_complete = events2.iter().any(|e| matches!(e, ExecutorEvent::ChainComplete { .. }));
    assert!(chain_complete, "Second execution should complete successfully");
}

#[tokio::test]
async fn test_sequential_chain_executions() {
    init_test_tracing();

    let mock_server = MockLmStudio::start().await;
    
    let mock_cli = MockLmsCli::new();
    mock_cli.add_available_model(TEST_MODEL_PATH, Some(4_000_000_000)).await;

    let client = LmStudioClient::with_port(mock_server.port());
    let (cmd_tx, mut event_rx) = TestableExecutor::spawn_with_mocks(client, mock_cli);

    // Run multiple chains sequentially
    for i in 0..3 {
        mock_server.mock_streaming_completion(vec![&format!("Response {}", i)]).await;

        let mut nodes = HashMap::new();
        let input_id = make_node_id();
        nodes.insert(input_id, NodeData::InputSource {
            text: format!("Input {}", i),
        });

        let model_id = make_node_id();
        nodes.insert(model_id, NodeData::ModelStep {
            model_path: TEST_MODEL_PATH.to_string(),
            system_prompt: "Process".to_string(),
            temperature: 0.7,
            context_length: 4096,
        });

        let output_id = make_node_id();
        nodes.insert(output_id, NodeData::OutputSink { result: String::new() });

        let connections = vec![
            conn!(input_id, model_id),
            conn!(model_id, output_id),
        ];
        let execution_order = vec![input_id, model_id, output_id];

        cmd_tx.send(ExecutorCommand::RunChain {
            nodes,
            connections,
            execution_order,
        }).await.unwrap();

        let events = collect_execution_results(&mut event_rx, 10).await.unwrap();
        
        let chain_complete = events.iter().any(|e| matches!(e, ExecutorEvent::ChainComplete { .. }));
        assert!(chain_complete, "Chain {} should complete", i);
    }
}

#[tokio::test]
async fn test_template_filters() {
    init_test_tracing();

    let mock_server = MockLmStudio::start().await;
    mock_server.mock_streaming_completion(vec!["Processed"]).await;

    let mock_cli = MockLmsCli::new();
    mock_cli.add_available_model(TEST_MODEL_PATH, Some(4_000_000_000)).await;

    let client = LmStudioClient::with_port(mock_server.port());
    let (cmd_tx, mut event_rx) = TestableExecutor::spawn_with_mocks(client, mock_cli);

    let mut nodes = HashMap::new();
    
    // Input with extra whitespace
    let input_id = make_node_id();
    nodes.insert(input_id, NodeData::InputSource {
        text: "  hello   world  ".to_string(),
    });

    // Modulator with trim_lines filter
    let modulator_id = make_node_id();
    nodes.insert(modulator_id, NodeData::Modulator {
        template: "{{ input | trim_lines }}".to_string(),
    });

    // Model
    let model_id = make_node_id();
    nodes.insert(model_id, NodeData::ModelStep {
        model_path: TEST_MODEL_PATH.to_string(),
        system_prompt: "Process".to_string(),
        temperature: 0.7,
        context_length: 4096,
    });

    // Output
    let output_id = make_node_id();
    nodes.insert(output_id, NodeData::OutputSink { result: String::new() });

    let connections = vec![
        conn!(input_id, modulator_id),
        conn!(modulator_id, model_id),
        conn!(model_id, output_id),
    ];
    let execution_order = vec![input_id, modulator_id, model_id, output_id];

    cmd_tx.send(ExecutorCommand::RunChain {
        nodes,
        connections,
        execution_order,
    }).await.unwrap();

    let events = collect_execution_results(&mut event_rx, 10).await.unwrap();
    
    let chain_complete = events.iter().any(|e| matches!(e, ExecutorEvent::ChainComplete { .. }));
    assert!(chain_complete);
}

#[tokio::test]
async fn test_model_switching() {
    init_test_tracing();

    let mock_server = MockLmStudio::start().await;
    
    let mock_cli = MockLmsCli::new();
    mock_cli.add_available_model("model-small.gguf", Some(2_000_000_000)).await;
    mock_cli.add_available_model("model-large.gguf", Some(8_000_000_000)).await;

    let client = LmStudioClient::with_port(mock_server.port());
    let (cmd_tx, mut event_rx) = TestableExecutor::spawn_with_mocks(client, mock_cli.clone());

    let mut nodes = HashMap::new();

    // Input
    let input_id = make_node_id();
    nodes.insert(input_id, NodeData::InputSource {
        text: "Test".to_string(),
    });

    // First model (small)
    let model_small_id = make_node_id();
    nodes.insert(model_small_id, NodeData::ModelStep {
        model_path: "model-small.gguf".to_string(),
        system_prompt: "Process".to_string(),
        temperature: 0.7,
        context_length: 2048,
    });

    // Second model (large)
    let model_large_id = make_node_id();
    nodes.insert(model_large_id, NodeData::ModelStep {
        model_path: "model-large.gguf".to_string(),
        system_prompt: "Refine".to_string(),
        temperature: 0.5,
        context_length: 8192,
    });

    // Output
    let output_id = make_node_id();
    nodes.insert(output_id, NodeData::OutputSink { result: String::new() });

    let connections = vec![
        conn!(input_id, model_small_id),
        conn!(model_small_id, model_large_id),
        conn!(model_large_id, output_id),
    ];
    let execution_order = vec![input_id, model_small_id, model_large_id, output_id];

    // Set up mocks
    mock_server.mock_streaming_completion(vec!["Small model output"]).await;
    mock_server.mock_streaming_completion(vec!["Large model output"]).await;

    cmd_tx.send(ExecutorCommand::RunChain {
        nodes,
        connections,
        execution_order,
    }).await.unwrap();

    let events = collect_execution_results(&mut event_rx, 10).await.unwrap();
    
    // Should have two model loading events (different models)
    let loading_events: Vec<_> = events.iter().filter(|e| matches!(e, ExecutorEvent::ModelLoading { .. })).collect();
    assert_eq!(loading_events.len(), 2, "Should load two different models");

    let chain_complete = events.iter().any(|e| matches!(e, ExecutorEvent::ChainComplete { .. }));
    assert!(chain_complete);
}

#[tokio::test]
async fn test_rapid_abort_and_restart() {
    init_test_tracing();

    let mock_server = MockLmStudio::start().await;
    mock_server.mock_streaming_completion(vec!["A"; 100]).await;

    let mock_cli = MockLmsCli::new();
    mock_cli.add_available_model(TEST_MODEL_PATH, Some(4_000_000_000)).await;

    let client = LmStudioClient::with_port(mock_server.port());
    let (cmd_tx, mut event_rx) = TestableExecutor::spawn_with_mocks(client, mock_cli);

    // Start first execution
    let mut nodes1 = HashMap::new();
    let input1_id = make_node_id();
    nodes1.insert(input1_id, NodeData::InputSource { text: "Test1".to_string() });
    let model1_id = make_node_id();
    nodes1.insert(model1_id, NodeData::ModelStep {
        model_path: TEST_MODEL_PATH.to_string(),
        system_prompt: "Process".to_string(),
        temperature: 0.7,
        context_length: 4096,
    });
    let connections1 = vec![conn!(input1_id, model1_id)];
    let execution_order1 = vec![input1_id, model1_id];

    let cmd_tx2 = cmd_tx.clone();
    tokio::spawn(async move {
        cmd_tx2.send(ExecutorCommand::RunChain {
            nodes: nodes1,
            connections: connections1,
            execution_order: execution_order1,
        }).await.unwrap();
    });

    // Quickly abort
    tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;
    cmd_tx.send(ExecutorCommand::Abort).await.unwrap();

    // Start second execution immediately
    tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;
    
    let mut nodes2 = HashMap::new();
    let input2_id = make_node_id();
    nodes2.insert(input2_id, NodeData::InputSource { text: "Test2".to_string() });
    let model2_id = make_node_id();
    nodes2.insert(model2_id, NodeData::ModelStep {
        model_path: TEST_MODEL_PATH.to_string(),
        system_prompt: "Process".to_string(),
        temperature: 0.7,
        context_length: 4096,
    });
    let connections2 = vec![conn!(input2_id, model2_id)];
    let execution_order2 = vec![input2_id, model2_id];

    cmd_tx.send(ExecutorCommand::RunChain {
        nodes: nodes2,
        connections: connections2,
        execution_order: execution_order2,
    }).await.unwrap();

    // Collect events
    let mut events = Vec::new();
    let timeout = tokio::time::Duration::from_secs(5);
    
    loop {
        match tokio::time::timeout(timeout, event_rx.recv()).await {
            Ok(Some(event)) => {
                let is_done = matches!(&event, ExecutorEvent::ChainComplete { .. } | ExecutorEvent::Error(_));
                events.push(event);
                if is_done {
                    break;
                }
            }
            Ok(None) => break,
            Err(_) => break,
        }
    }

    // Should have completed or errored
    assert!(!events.is_empty());
}
