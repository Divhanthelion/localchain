//! Testable executor that uses mocked dependencies
//!
//! This module provides a version of the Executor that can work with
//! mocked HTTP and CLI backends for integration testing.

use std::collections::HashMap;
use tokio::sync::mpsc;

use localchain::cognitive::{ChatCompletionRequest, ChatMessage, LmStudioClient, StreamEvent};
use localchain::gui::nodes::NodeData;
use localchain::modulation::TemplateEngine;
use localchain::orchestration::{ExecutorCommand, ExecutorEvent};
use egui_node_graph2::{NodeId, InputId, OutputId};
use uuid::Uuid;

use crate::common::mock_cli::{LmsCli, LoadConfig, GpuOffload};

/// A testable executor that can work with mocked backends
pub struct TestableExecutor {
    client: LmStudioClient,
    template_engine: TemplateEngine,
    command_rx: mpsc::Receiver<ExecutorCommand>,
    event_tx: mpsc::Sender<ExecutorEvent>,
    current_model: Option<String>,
    aborted: bool,
    /// Mock CLI handler (optional)
    mock_cli: Option<crate::common::mock_cli::MockLmsCli>,
}

impl TestableExecutor {
    /// Create channels and spawn the executor with a custom client
    pub fn spawn_with_client(client: LmStudioClient) -> (mpsc::Sender<ExecutorCommand>, mpsc::Receiver<ExecutorEvent>) {
        let (cmd_tx, cmd_rx) = mpsc::channel(32);
        let (event_tx, event_rx) = mpsc::channel(100);

        let executor = Self {
            client,
            template_engine: TemplateEngine::new(),
            command_rx: cmd_rx,
            event_tx,
            current_model: None,
            aborted: false,
            mock_cli: None,
        };

        tokio::spawn(async move {
            executor.run().await;
        });

        (cmd_tx, event_rx)
    }

    /// Create with both custom client and mock CLI
    pub fn spawn_with_mocks(
        client: LmStudioClient,
        mock_cli: crate::common::mock_cli::MockLmsCli,
    ) -> (mpsc::Sender<ExecutorCommand>, mpsc::Receiver<ExecutorEvent>) {
        let (cmd_tx, cmd_rx) = mpsc::channel(32);
        let (event_tx, event_rx) = mpsc::channel(100);

        let executor = Self {
            client,
            template_engine: TemplateEngine::new(),
            command_rx: cmd_rx,
            event_tx,
            current_model: None,
            aborted: false,
            mock_cli: Some(mock_cli),
        };

        tokio::spawn(async move {
            executor.run().await;
        });

        (cmd_tx, event_rx)
    }

    /// Main execution loop
    async fn run(mut self) {
        while let Some(cmd) = self.command_rx.recv().await {
            match cmd {
                ExecutorCommand::RunChain {
                    nodes,
                    connections,
                    execution_order,
                } => {
                    self.aborted = false;
                    if let Err(e) = self
                        .execute_chain(nodes, connections, execution_order)
                        .await
                    {
                        let _ = self.event_tx.send(ExecutorEvent::Error(e.to_string())).await;
                    }
                }
                ExecutorCommand::Abort => {
                    self.aborted = true;
                    // Cleanup current model using mock if available
                    if let Some(ref cli) = self.mock_cli {
                        let _ = cli.unload_model("active_worker_node").await;
                    }
                    self.current_model = None;
                }
            }
        }
    }

    /// Execute a workflow graph
    async fn execute_chain(
        &mut self,
        nodes: HashMap<NodeId, NodeData>,
        connections: Vec<(OutputId, InputId, NodeId, NodeId)>,
        execution_order: Vec<NodeId>,
    ) -> anyhow::Result<()> {
        let mut outputs: HashMap<NodeId, String> = HashMap::new();

        for node_id in execution_order {
            if self.aborted {
                return Err(anyhow::anyhow!("Execution aborted"));
            }

            let node = nodes
                .get(&node_id)
                .ok_or_else(|| anyhow::anyhow!("Node not found: {:?}", node_id))?;

            let _ = self
                .event_tx
                .send(ExecutorEvent::StepStarted { node_id })
                .await;

            let result = match node {
                NodeData::InputSource { text } => {
                    // Simply output the input text
                    text.clone()
                }
                NodeData::ModelStep {
                    model_path,
                    system_prompt,
                    temperature,
                    context_length,
                } => {
                    // Get input from connected node
                    let input = self.get_node_input(&nodes, &outputs, &connections, node_id)?;

                    // Load model if different from current
                    self.ensure_model_loaded(model_path, *context_length).await?;

                    // Run inference with streaming
                    let messages = vec![
                        ChatMessage::system(system_prompt),
                        ChatMessage::user(&input),
                    ];

                    let request = ChatCompletionRequest::new("active_worker_node", messages)
                        .with_temperature(*temperature);

                    // Use streaming for real-time feedback
                    let mut rx = self.client.complete_stream(request).await?;
                    let mut full_response = String::new();

                    while let Some(event) = rx.recv().await {
                        if self.aborted {
                            return Err(anyhow::anyhow!("Execution aborted"));
                        }

                        match event {
                            StreamEvent::Token(token) => {
                                full_response.push_str(&token);
                                let _ = self
                                    .event_tx
                                    .send(ExecutorEvent::Token {
                                        node_id,
                                        token,
                                    })
                                    .await;
                            }
                            StreamEvent::Done => break,
                            StreamEvent::Error(e) => {
                                return Err(anyhow::anyhow!("Stream error: {}", e));
                            }
                        }
                    }

                    full_response
                }
                NodeData::Modulator { template } => {
                    let input = self.get_node_input(&nodes, &outputs, &connections, node_id)?;
                    self.template_engine.render(template, &input)?
                }
                NodeData::OutputSink { .. } => {
                    // Get the input and store it
                    self.get_node_input(&nodes, &outputs, &connections, node_id)?
                }
            };

            outputs.insert(node_id, result.clone());

            let _ = self
                .event_tx
                .send(ExecutorEvent::StepComplete {
                    node_id,
                    output: result,
                })
                .await;
        }

        // Unload model when done using mock if available
        if self.current_model.is_some() {
            if let Some(ref cli) = self.mock_cli {
                let _ = cli.unload_model("active_worker_node").await;
            }
            self.current_model = None;
        }

        let _ = self
            .event_tx
            .send(ExecutorEvent::ChainComplete { outputs })
            .await;

        Ok(())
    }

    /// Get input for a node from its connected source
    fn get_node_input(
        &self,
        _nodes: &HashMap<NodeId, NodeData>,
        outputs: &HashMap<NodeId, String>,
        connections: &[(OutputId, InputId, NodeId, NodeId)],
        node_id: NodeId,
    ) -> anyhow::Result<String> {
        // Find a connection that feeds into this node
        for (_output_id, _input_id, source_node_id, target_node_id) in connections {
            if *target_node_id == node_id {
                // Found a connection to this node
                if let Some(output) = outputs.get(source_node_id) {
                    return Ok(output.clone());
                }
            }
        }

        // No connection found - check if node has default input
        Ok(String::new())
    }

    /// Ensure the correct model is loaded
    async fn ensure_model_loaded(
        &mut self,
        model_path: &str,
        _context_length: usize,
    ) -> anyhow::Result<()> {
        // Skip if same model already loaded
        if self.current_model.as_deref() == Some(model_path) {
            return Ok(());
        }

        // Unload current model if different
        if self.current_model.is_some() {
            if let Some(ref cli) = self.mock_cli {
                let _ = cli.unload_model("active_worker_node").await;
            }
            self.current_model = None;
        }

        // Send loading event
        let _ = self
            .event_tx
            .send(ExecutorEvent::ModelLoading {
                model_path: model_path.to_string(),
            })
            .await;

        // Load new model using mock CLI if available
        if let Some(ref cli) = self.mock_cli {
            let config = LoadConfig {
                model_path: model_path.to_string(),
                identifier: "active_worker_node".to_string(),
                gpu: GpuOffload::Max,
                context_length: Some(4096),
                ttl: None,
            };

            cli.load_model(config).await?;
            cli.wait_for_model_ready("active_worker_node", 120000).await?;
        }

        self.current_model = Some(model_path.to_string());

        let _ = self
            .event_tx
            .send(ExecutorEvent::ModelLoaded {
                model_path: model_path.to_string(),
            })
            .await;

        Ok(())
    }
}

/// Create a NodeId from a Uuid
pub fn make_node_id() -> NodeId {
    // NodeId is a newtype around slotmap::KeyData which can be created from a u64
    // We use the lower 64 bits of the uuid
    let uuid = Uuid::new_v4();
    let bytes = uuid.as_bytes();
    let key_data = slotmap::KeyData::from_ffi(
        ((bytes[0] as u64) << 56) |
        ((bytes[1] as u64) << 48) |
        ((bytes[2] as u64) << 40) |
        ((bytes[3] as u64) << 32) |
        ((bytes[4] as u64) << 24) |
        ((bytes[5] as u64) << 16) |
        ((bytes[6] as u64) << 8) |
        (bytes[7] as u64)
    );
    NodeId::from(key_data)
}

/// Create an InputId from a Uuid
pub fn make_input_id() -> InputId {
    let uuid = Uuid::new_v4();
    let bytes = uuid.as_bytes();
    let key_data = slotmap::KeyData::from_ffi(
        ((bytes[0] as u64) << 56) |
        ((bytes[1] as u64) << 48) |
        ((bytes[2] as u64) << 40) |
        ((bytes[3] as u64) << 32) |
        ((bytes[4] as u64) << 24) |
        ((bytes[5] as u64) << 16) |
        ((bytes[6] as u64) << 8) |
        (bytes[7] as u64)
    );
    InputId::from(key_data)
}

/// Create an OutputId from a Uuid
pub fn make_output_id() -> OutputId {
    let uuid = Uuid::new_v4();
    let bytes = uuid.as_bytes();
    let key_data = slotmap::KeyData::from_ffi(
        ((bytes[0] as u64) << 56) |
        ((bytes[1] as u64) << 48) |
        ((bytes[2] as u64) << 40) |
        ((bytes[3] as u64) << 32) |
        ((bytes[4] as u64) << 24) |
        ((bytes[5] as u64) << 16) |
        ((bytes[6] as u64) << 8) |
        (bytes[7] as u64)
    );
    OutputId::from(key_data)
}

/// Helper to create a simple linear chain of nodes for testing
pub fn create_linear_chain(
    input_text: &str,
    model_path: &str,
    system_prompt: &str,
) -> (HashMap<NodeId, NodeData>, Vec<(OutputId, InputId, NodeId, NodeId)>, Vec<NodeId>) {
    let mut nodes = HashMap::new();
    let mut connections = Vec::new();

    // Create input node
    let input_id = make_node_id();
    let input_node = NodeData::InputSource {
        text: input_text.to_string(),
    };
    nodes.insert(input_id, input_node);

    // Create model step node
    let model_id = make_node_id();
    let model_node = NodeData::ModelStep {
        model_path: model_path.to_string(),
        system_prompt: system_prompt.to_string(),
        temperature: 0.7,
        context_length: 4096,
    };
    nodes.insert(model_id, model_node);

    // Create output node
    let output_id = make_node_id();
    let output_node = NodeData::OutputSink {
        result: String::new(),
    };
    nodes.insert(output_id, output_node);

    // Create connections - use helper functions to create IDs
    let output_port = make_output_id();
    let model_input_port = make_input_id();
    let model_output_port = make_output_id();
    let output_input_port = make_input_id();

    // Input -> Model
    connections.push((output_port, model_input_port, input_id, model_id));
    // Model -> Output
    connections.push((model_output_port, output_input_port, model_id, output_id));

    // Execution order: input, model, output
    let execution_order = vec![input_id, model_id, output_id];

    (nodes, connections, execution_order)
}

/// Helper to create a chain with a modulator node
pub fn create_modulated_chain(
    input_text: &str,
    template: &str,
    model_path: &str,
    system_prompt: &str,
) -> (HashMap<NodeId, NodeData>, Vec<(OutputId, InputId, NodeId, NodeId)>, Vec<NodeId>) {
    let mut nodes = HashMap::new();
    let mut connections = Vec::new();

    // Create input node
    let input_id = make_node_id();
    let input_node = NodeData::InputSource {
        text: input_text.to_string(),
    };
    nodes.insert(input_id, input_node);

    // Create modulator node
    let modulator_id = make_node_id();
    let modulator_node = NodeData::Modulator {
        template: template.to_string(),
    };
    nodes.insert(modulator_id, modulator_node);

    // Create model step node
    let model_id = make_node_id();
    let model_node = NodeData::ModelStep {
        model_path: model_path.to_string(),
        system_prompt: system_prompt.to_string(),
        temperature: 0.7,
        context_length: 4096,
    };
    nodes.insert(model_id, model_node);

    // Create output node
    let output_id = make_node_id();
    let output_node = NodeData::OutputSink {
        result: String::new(),
    };
    nodes.insert(output_id, output_node);

    // Create port IDs
    let input_output_port = make_output_id();
    let modulator_input_port = make_input_id();
    let modulator_output_port = make_output_id();
    let model_input_port = make_input_id();
    let model_output_port = make_output_id();
    let output_input_port = make_input_id();

    // Connections
    connections.push((input_output_port, modulator_input_port, input_id, modulator_id));
    connections.push((modulator_output_port, model_input_port, modulator_id, model_id));
    connections.push((model_output_port, output_input_port, model_id, output_id));

    // Execution order
    let execution_order = vec![input_id, modulator_id, model_id, output_id];

    (nodes, connections, execution_order)
}

/// Collect all events from the executor until ChainComplete or Error
pub async fn collect_execution_results(
    event_rx: &mut mpsc::Receiver<ExecutorEvent>,
    timeout_secs: u64,
) -> anyhow::Result<Vec<ExecutorEvent>> {
    let timeout = tokio::time::Duration::from_secs(timeout_secs);
    let mut events = Vec::new();

    loop {
        match tokio::time::timeout(timeout, event_rx.recv()).await {
            Ok(Some(event)) => {
                let is_complete = matches!(
                    &event,
                    ExecutorEvent::ChainComplete { .. } | ExecutorEvent::Error(_)
                );
                events.push(event);
                if is_complete {
                    break;
                }
            }
            Ok(None) => anyhow::bail!("Event channel closed unexpectedly"),
            Err(_) => anyhow::bail!("Timeout waiting for execution to complete"),
        }
    }

    Ok(events)
}
