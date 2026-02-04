//! Actor-based execution engine

use anyhow::Result;
use egui_node_graph2::{InputId, NodeId, OutputId};
use std::collections::HashMap;
use std::future::Future;

use tokio::sync::mpsc;
use tokio::time::sleep;
use tracing::{debug, warn};

use crate::cognitive::{ChatCompletionRequest, ChatMessage, LmStudioClient, StreamEvent};
use crate::gui::nodes::NodeData;
use crate::infrastructure::{
    load_model, unload_model, wait_for_model_ready, GpuOffload, LoadConfig,
};
use crate::modulation::TemplateEngine;
use crate::utils::RetryConfig;

/// Commands sent to the executor
#[derive(Debug)]
pub enum ExecutorCommand {
    /// Execute a chain with the given nodes and connections
    /// Connections are (output_id, input_id, source_node_id, target_node_id)
    RunChain {
        nodes: HashMap<NodeId, NodeData>,
        connections: Vec<(OutputId, InputId, NodeId, NodeId)>,
        execution_order: Vec<NodeId>,
    },
    /// Abort the current execution
    Abort,
}

/// Events emitted by the executor
#[derive(Debug, Clone)]
pub enum ExecutorEvent {
    /// A step has started executing
    StepStarted { node_id: NodeId },
    /// A token was received during streaming
    Token { node_id: NodeId, token: String },
    /// A step has completed with output
    StepComplete { node_id: NodeId, output: String },
    /// The entire chain has completed
    ChainComplete {
        outputs: HashMap<NodeId, String>,
    },
    /// An error occurred
    Error(String),
    /// Model is being loaded
    ModelLoading { model_path: String },
    /// Model has been loaded
    ModelLoaded { model_path: String },
    /// A retry attempt is being made after a transient failure
    RetryAttempt {
        operation: String,
        attempt: u32,
        max_attempts: u32,
        delay_ms: u64,
        reason: String,
    },
}

/// The execution engine
pub struct Executor {
    client: LmStudioClient,
    template_engine: TemplateEngine,
    command_rx: mpsc::Receiver<ExecutorCommand>,
    event_tx: mpsc::Sender<ExecutorEvent>,
    current_model: Option<String>,
    aborted: bool,
    retry_config: RetryConfig,
}

/// Retry a fallible async operation with exponential backoff.
/// 
/// This is a generic retry utility that can be used for any async operation
/// that may fail due to transient errors.
/// 
/// # Arguments
/// 
/// * `operation` - A closure that returns a future resolving to Result<T>
/// * `operation_name` - Name of the operation for logging and events
/// * `config` - Retry configuration (max retries, delays, etc.)
/// * `event_tx` - Optional channel to send retry events for UI feedback
/// 
/// # Example
/// 
/// ```rust,ignore
/// let result = retry_with_backoff(
///     || Box::pin(async { some_fallible_op().await }),
///     "my_operation",
///     &retry_config,
///     Some(&event_tx),
/// ).await?;
/// ```
pub async fn retry_with_backoff<T, F, Fut>(
    mut operation: F,
    operation_name: &str,
    config: &RetryConfig,
    event_tx: Option<&mpsc::Sender<ExecutorEvent>>,
) -> Result<T>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T>>,
{
    let mut attempt: u32 = 0;
    let max_attempts = config.max_retries;

    loop {
        match operation().await {
            Ok(result) => {
                if attempt > 0 {
                    debug!("{} succeeded on attempt {}", operation_name, attempt + 1);
                }
                return Ok(result);
            }
            Err(e) => {
                let error_msg = e.to_string();
                
                if !config.should_retry(attempt) {
                    warn!(
                        "{} failed after {} attempts: {}",
                        operation_name,
                        attempt + 1,
                        error_msg
                    );
                    return Err(e);
                }

                let delay = config.delay_for_attempt(attempt);
                let delay_ms = delay.as_millis() as u64;

                warn!(
                    "{} failed (attempt {}/{}): {}. Retrying in {}ms...",
                    operation_name,
                    attempt + 1,
                    max_attempts + 1,
                    error_msg,
                    delay_ms
                );

                // Send retry event for UI feedback
                if let Some(tx) = event_tx {
                    let _ = tx
                        .send(ExecutorEvent::RetryAttempt {
                            operation: operation_name.to_string(),
                            attempt: attempt + 1,
                            max_attempts: max_attempts + 1,
                            delay_ms,
                            reason: error_msg,
                        })
                        .await;
                }

                sleep(delay).await;
                attempt += 1;
            }
        }
    }
}

impl Executor {
    /// Create channels and spawn the executor
    pub fn spawn() -> (mpsc::Sender<ExecutorCommand>, mpsc::Receiver<ExecutorEvent>) {
        let (cmd_tx, cmd_rx) = mpsc::channel(32);
        let (event_tx, event_rx) = mpsc::channel(100);

        let executor = Self {
            client: LmStudioClient::new(),
            template_engine: TemplateEngine::new(),
            command_rx: cmd_rx,
            event_tx,
            current_model: None,
            aborted: false,
            retry_config: RetryConfig::default(),
        };

        tokio::spawn(async move {
            executor.run().await;
        });

        (cmd_tx, event_rx)
    }

    /// Create channels and spawn the executor with custom retry configuration
    pub fn spawn_with_config(
        retry_config: RetryConfig,
    ) -> (mpsc::Sender<ExecutorCommand>, mpsc::Receiver<ExecutorEvent>) {
        let (cmd_tx, cmd_rx) = mpsc::channel(32);
        let (event_tx, event_rx) = mpsc::channel(100);

        let executor = Self {
            client: LmStudioClient::new(),
            template_engine: TemplateEngine::new(),
            command_rx: cmd_rx,
            event_tx,
            current_model: None,
            aborted: false,
            retry_config,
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
                    // Cleanup current model
                    if let Some(_model) = self.current_model.take() {
                        let _ = unload_model("active_worker_node").await;
                    }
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
    ) -> Result<()> {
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

                    // Load model if different from current (with retry logic)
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

        // Unload model when done
        if self.current_model.is_some() {
            let _ = unload_model("active_worker_node").await;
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
        connections: &[(OutputId, InputId, NodeId, NodeId)], // (output_id, input_id, source_node, target_node)
        node_id: NodeId,
    ) -> Result<String> {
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

    /// Ensure the correct model is loaded with retry logic
    async fn ensure_model_loaded(&mut self, model_path: &str, context_length: usize) -> Result<()> {
        // Skip if same model already loaded
        if self.current_model.as_deref() == Some(model_path) {
            return Ok(());
        }

        // Unload current model if different
        if self.current_model.is_some() {
            let _ = unload_model("active_worker_node").await;
            self.current_model = None;
        }

        // Send loading event
        let _ = self
            .event_tx
            .send(ExecutorEvent::ModelLoading {
                model_path: model_path.to_string(),
            })
            .await;

        // Load new model with retry logic
        let config = LoadConfig {
            model_path: model_path.to_string(),
            identifier: "active_worker_node".to_string(),
            gpu: GpuOffload::Max,
            context_length: Some(context_length),
            ttl: None,
        };

        // Retry load_model with exponential backoff
        let load_config_clone = config.clone();
        retry_with_backoff(
            || async {
                let cfg = load_config_clone.clone();
                load_model(cfg).await
            },
            "load_model",
            &self.retry_config,
            Some(&self.event_tx),
        )
        .await?;

        // Retry wait_for_model_ready with exponential backoff
        retry_with_backoff(
            || async { wait_for_model_ready("active_worker_node", 120000).await },
            "wait_for_model_ready",
            &self.retry_config,
            Some(&self.event_tx),
        )
        .await?;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_retry_with_backoff_success() {
        let config = RetryConfig {
            max_retries: 3,
            base_delay_ms: 10,
            max_delay_ms: 100,
            backoff_multiplier: 2.0,
        };

        let (tx, _rx) = mpsc::channel(10);
        let call_count = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let count_clone = call_count.clone();

        let result: Result<i32> = retry_with_backoff(
            || async {
                let count = count_clone.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if count < 2 {
                    Err(anyhow::anyhow!("Transient error"))
                } else {
                    Ok(42)
                }
            },
            "test_op",
            &config,
            Some(&tx),
        )
        .await;

        assert_eq!(result.unwrap(), 42);
        assert_eq!(call_count.load(std::sync::atomic::Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn test_retry_with_backoff_exhausted() {
        let config = RetryConfig {
            max_retries: 2,
            base_delay_ms: 10,
            max_delay_ms: 100,
            backoff_multiplier: 2.0,
        };

        let (tx, _rx) = mpsc::channel(10);
        let call_count = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let count_clone = call_count.clone();

        let result: Result<i32> = retry_with_backoff(
            || async {
                count_clone.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Err(anyhow::anyhow!("Persistent error"))
            },
            "test_op",
            &config,
            Some(&tx),
        )
        .await;

        assert!(result.is_err());
        assert_eq!(call_count.load(std::sync::atomic::Ordering::SeqCst), 3); // Initial + 2 retries
    }

    #[tokio::test]
    async fn test_retry_with_backoff_no_retries() {
        let config = RetryConfig {
            max_retries: 0,
            base_delay_ms: 10,
            max_delay_ms: 100,
            backoff_multiplier: 2.0,
        };

        let (tx, _rx) = mpsc::channel(10);
        let call_count = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let count_clone = call_count.clone();

        let result: Result<i32> = retry_with_backoff(
            || async {
                count_clone.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Err(anyhow::anyhow!("Error"))
            },
            "test_op",
            &config,
            Some(&tx),
        )
        .await;

        assert!(result.is_err());
        assert_eq!(call_count.load(std::sync::atomic::Ordering::SeqCst), 1); // Only initial attempt
    }
}
