//! Main application state and UI

use eframe::egui;
use egui_node_graph2::{NodeId, NodeResponse};
use std::collections::HashMap;
use tokio::sync::mpsc;

use crate::gui::graph_traits::{
    AllNodeTemplates, GraphUserState, LocalChainEditor, LocalChainGraphResponse, NodeGraphResponse,
};
use crate::gui::nodes::NodeData;
use crate::gui::serialization::{show_open_dialog, show_save_dialog, load_workflow, save_workflow};
use crate::orchestration::{ExecutorCommand, ExecutorEvent, Executor};

/// Main application state
pub struct App {
    /// The node graph editor state
    graph_editor: LocalChainEditor,

    /// User state for graph operations
    graph_state: GraphUserState,

    /// Runtime handle for async operations
    runtime: tokio::runtime::Runtime,

    /// Channel to send commands to executor
    command_tx: Option<mpsc::Sender<ExecutorCommand>>,

    /// Channel to receive events from executor
    event_rx: Option<mpsc::Receiver<ExecutorEvent>>,

    /// Current execution status
    status: ExecutionStatus,

    /// Log messages
    log: Vec<String>,

    /// Selected node for property editing
    selected_node: Option<NodeId>,

    /// Node outputs from last execution
    node_outputs: HashMap<NodeId, String>,

    /// Currently executing node
    executing_node: Option<NodeId>,

    /// Streaming output buffer for current node
    streaming_buffer: String,
    
    /// Current workflow file path (for save/open)
    current_file_path: Option<std::path::PathBuf>,
}

#[derive(Debug, Clone, Default)]
pub enum ExecutionStatus {
    #[default]
    Idle,
    LoadingModel(String),
    Running,
    Complete,
    Error(String),
}

impl App {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let runtime = tokio::runtime::Runtime::new().expect("Failed to create Tokio runtime");

        // Spawn the executor
        let (command_tx, event_rx) = runtime.block_on(async { Executor::spawn() });

        Self {
            graph_editor: LocalChainEditor::default(),
            graph_state: GraphUserState::default(),
            runtime,
            command_tx: Some(command_tx),
            event_rx: Some(event_rx),
            status: ExecutionStatus::default(),
            log: Vec::new(),
            selected_node: None,
            node_outputs: HashMap::new(),
            executing_node: None,
            streaming_buffer: String::new(),
            current_file_path: None,
        }
    }

    fn log(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        tracing::info!("{}", msg);
        self.log.push(format!("[{}] {}", chrono_lite(), msg));
        if self.log.len() > 100 {
            self.log.remove(0);
        }
    }

    /// Save workflow to a file
    fn save_workflow(&mut self, path: Option<std::path::PathBuf>) {
        match path {
            Some(path) => {
                match save_workflow(&self.graph_editor, &self.graph_state, &path) {
                    Ok(_) => {
                        self.current_file_path = Some(path.clone());
                        self.log(format!("Workflow saved to: {}", path.display()));
                    }
                    Err(e) => {
                        self.log(format!("Failed to save workflow: {}", e));
                    }
                }
            }
            None => {
                // Show save dialog
                if let Some(path) = show_save_dialog() {
                    self.save_workflow(Some(path));
                }
            }
        }
    }

    /// Save workflow with dialog (always prompt for location)
    fn save_workflow_as(&mut self) {
        if let Some(path) = show_save_dialog() {
            self.save_workflow(Some(path));
        }
    }

    /// Load workflow from a file
    fn load_workflow(&mut self) {
        if let Some(path) = show_open_dialog() {
            match load_workflow(&path) {
                Ok((editor, user_state)) => {
                    self.graph_editor = editor;
                    self.graph_state = user_state;
                    self.current_file_path = Some(path.clone());
                    self.selected_node = None;
                    self.node_outputs.clear();
                    self.log(format!("Workflow loaded from: {}", path.display()));
                }
                Err(e) => {
                    self.log(format!("Failed to load workflow: {}", e));
                }
            }
        }
    }

    /// Create a new workflow (clear current)
    fn new_workflow(&mut self) {
        self.graph_editor = LocalChainEditor::default();
        self.graph_state = GraphUserState::default();
        self.current_file_path = None;
        self.selected_node = None;
        self.node_outputs.clear();
        self.log("New workflow created");
    }

    /// Extract graph data for execution
    fn extract_execution_data(
        &self,
    ) -> (
        HashMap<NodeId, NodeData>,
        Vec<(egui_node_graph2::OutputId, egui_node_graph2::InputId, NodeId, NodeId)>,
        Vec<NodeId>,
    ) {
        // Extract nodes
        let nodes: HashMap<NodeId, NodeData> = self
            .graph_editor
            .graph
            .nodes
            .iter()
            .map(|(id, node)| (id, node.user_data.clone()))
            .collect();

        // Extract connections using iter_connections()
        // Returns (InputId, OutputId) pairs, we also resolve the node IDs
        let connections: Vec<_> = self
            .graph_editor
            .graph
            .iter_connections()
            .map(|(input_id, output_id)| {
                let target_node = self.graph_editor.graph[input_id].node;
                let source_node = self.graph_editor.graph[output_id].node;
                (output_id, input_id, source_node, target_node)
            })
            .collect();

        // Compute execution order (topological sort)
        let execution_order = self.compute_execution_order();

        (nodes, connections, execution_order)
    }

    /// Compute topological execution order
    fn compute_execution_order(&self) -> Vec<NodeId> {
        let mut order = Vec::new();
        let mut visited = std::collections::HashSet::new();
        let mut temp_visited = std::collections::HashSet::new();

        // Build a map of node -> nodes that feed into it
        let mut dependencies: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
        for (input_id, output_id) in self.graph_editor.graph.iter_connections() {
            let target_node = self.graph_editor.graph[input_id].node;
            let source_node = self.graph_editor.graph[output_id].node;
            dependencies.entry(target_node).or_default().push(source_node);
        }

        fn visit(
            node_id: NodeId,
            dependencies: &HashMap<NodeId, Vec<NodeId>>,
            visited: &mut std::collections::HashSet<NodeId>,
            temp_visited: &mut std::collections::HashSet<NodeId>,
            order: &mut Vec<NodeId>,
        ) {
            if visited.contains(&node_id) {
                return;
            }
            if temp_visited.contains(&node_id) {
                return; // Cycle detected, skip
            }

            temp_visited.insert(node_id);

            // Visit all nodes that feed into this node
            if let Some(deps) = dependencies.get(&node_id) {
                for &dep_node_id in deps {
                    visit(dep_node_id, dependencies, visited, temp_visited, order);
                }
            }

            temp_visited.remove(&node_id);
            visited.insert(node_id);
            order.push(node_id);
        }

        for (node_id, _) in self.graph_editor.graph.nodes.iter() {
            visit(
                node_id,
                &dependencies,
                &mut visited,
                &mut temp_visited,
                &mut order,
            );
        }

        order
    }

    /// Start chain execution
    fn start_execution(&mut self) {
        let (nodes, connections, execution_order) = self.extract_execution_data();

        if nodes.is_empty() {
            self.log("No nodes to execute");
            return;
        }

        self.log(format!(
            "Starting execution with {} nodes",
            execution_order.len()
        ));
        self.status = ExecutionStatus::Running;
        self.node_outputs.clear();
        self.streaming_buffer.clear();

        if let Some(tx) = &self.command_tx {
            let _ = tx.try_send(ExecutorCommand::RunChain {
                nodes,
                connections,
                execution_order,
            });
        }
    }

    /// Handle responses from the graph editor
    fn handle_graph_response(&mut self, response: LocalChainGraphResponse) {
        // Handle node responses
        for node_response in response.node_responses {
            match node_response {
                NodeResponse::User(NodeGraphResponse::RunNode(node_id)) => {
                    self.log(format!("Run requested for node {:?}", node_id));
                    // TODO: Single node execution
                }
                NodeResponse::User(NodeGraphResponse::ParameterChanged { node_id, param }) => {
                    tracing::debug!("Parameter '{}' changed on node {:?}", param, node_id);
                }
                NodeResponse::SelectNode(node_id) => {
                    self.selected_node = Some(node_id);
                }
                NodeResponse::DeleteNodeFull { node_id, node: _ } => {
                    self.log(format!("Deleted node {:?}", node_id));
                    if self.selected_node == Some(node_id) {
                        self.selected_node = None;
                    }
                    self.node_outputs.remove(&node_id);
                }
                NodeResponse::ConnectEventEnded { output, input, .. } => {
                    let source_node = self.graph_editor.graph[output].node;
                    let target_node = self.graph_editor.graph[input].node;
                    self.log(format!("Connected {:?} -> {:?}", source_node, target_node));
                }
                NodeResponse::DisconnectEvent { output, input } => {
                    let source_node = self.graph_editor.graph[output].node;
                    let target_node = self.graph_editor.graph[input].node;
                    self.log(format!("Disconnected {:?} -> {:?}", source_node, target_node));
                }
                _ => {}
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Handle keyboard shortcuts
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
            let path = self.current_file_path.clone();
            self.save_workflow(path);
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::O)) {
            self.load_workflow();
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::N)) {
            self.new_workflow();
        }

        // Process events from executor
        let events: Vec<_> = if let Some(rx) = &mut self.event_rx {
            let mut events = Vec::new();
            while let Ok(event) = rx.try_recv() {
                events.push(event);
            }
            events
        } else {
            Vec::new()
        };

        for event in events {
            match event {
                ExecutorEvent::StepStarted { node_id } => {
                    self.executing_node = Some(node_id);
                    self.graph_state.active_node = Some(node_id);
                    self.streaming_buffer.clear();
                    self.log(format!("Executing node..."));
                }
                ExecutorEvent::Token { node_id: _, token } => {
                    self.streaming_buffer.push_str(&token);
                }
                ExecutorEvent::StepComplete { node_id, output } => {
                    self.node_outputs.insert(node_id, output.clone());
                    self.executing_node = None;
                    self.graph_state.active_node = None;

                    // Update OutputSink nodes with their results
                    if let Some(node) = self.graph_editor.graph.nodes.get_mut(node_id) {
                        if let NodeData::OutputSink { result } = &mut node.user_data {
                            *result = output;
                        }
                    }

                    self.log("Step complete");
                }
                ExecutorEvent::ChainComplete { outputs: _ } => {
                    self.status = ExecutionStatus::Complete;
                    self.executing_node = None;
                    self.graph_state.active_node = None;
                    self.log("Chain execution complete!");
                }
                ExecutorEvent::Error(e) => {
                    self.status = ExecutionStatus::Error(e.clone());
                    self.executing_node = None;
                    self.graph_state.active_node = None;
                    self.log(format!("Error: {}", e));
                }
                ExecutorEvent::ModelLoading { model_path } => {
                    self.status = ExecutionStatus::LoadingModel(model_path.clone());
                    let model_name = model_path.split('/').last().unwrap_or(&model_path);
                    self.log(format!("Loading model: {}", model_name));
                }
                ExecutorEvent::ModelLoaded { model_path } => {
                    let model_name = model_path.split('/').last().unwrap_or(&model_path);
                    self.log(format!("Model loaded: {}", model_name));
                    self.status = ExecutionStatus::Running;
                }
                ExecutorEvent::RetryAttempt { operation, attempt, max_attempts, delay_ms, reason } => {
                    self.log(format!(
                        "Retry {}/{} for {} ({}ms delay): {}",
                        attempt, max_attempts, operation, delay_ms, reason
                    ));
                }
            }
        }

        // Top panel - toolbar
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("LocalChain");
                ui.separator();

                // File menu buttons
                if ui.button("📄 New").clicked() {
                    self.new_workflow();
                }
                
                if ui.button("📂 Open...").clicked() {
                    self.load_workflow();
                }
                
                // Save button - use current path if available, otherwise show dialog
                if ui.button("💾 Save").clicked() {
                    let path = self.current_file_path.clone();
                    self.save_workflow(path);
                }
                
                if ui.button("💾 Save As...").clicked() {
                    self.save_workflow_as();
                }

                ui.separator();

                let can_run = matches!(
                    self.status,
                    ExecutionStatus::Idle | ExecutionStatus::Complete | ExecutionStatus::Error(_)
                );

                if ui
                    .add_enabled(can_run, egui::Button::new("▶ Run Chain"))
                    .clicked()
                {
                    self.start_execution();
                }

                if matches!(
                    self.status,
                    ExecutionStatus::Running | ExecutionStatus::LoadingModel(_)
                ) {
                    if ui.button("⏹ Abort").clicked() {
                        if let Some(tx) = &self.command_tx {
                            let _ = tx.try_send(ExecutorCommand::Abort);
                        }
                        self.status = ExecutionStatus::Idle;
                        self.executing_node = None;
                        self.graph_state.active_node = None;
                    }
                    ui.spinner();
                }

                ui.separator();

                match &self.status {
                    ExecutionStatus::Idle => {
                        ui.label("Ready");
                    }
                    ExecutionStatus::LoadingModel(path) => {
                        let name = path.split('/').last().unwrap_or(path);
                        ui.colored_label(
                            egui::Color32::YELLOW,
                            format!("Loading: {}", name),
                        );
                    }
                    ExecutionStatus::Running => {
                        ui.colored_label(egui::Color32::LIGHT_BLUE, "Running...");
                    }
                    ExecutionStatus::Complete => {
                        ui.colored_label(egui::Color32::GREEN, "✓ Complete");
                    }
                    ExecutionStatus::Error(e) => {
                        ui.colored_label(
                            egui::Color32::RED,
                            format!("✗ {}", truncate(e, 40)),
                        );
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Show current file name if available
                    if let Some(path) = &self.current_file_path {
                        let file_name = path.file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("Untitled");
                        ui.label(egui::RichText::new(file_name).weak());
                        ui.label("File:");
                    } else {
                        ui.label(egui::RichText::new("Untitled").weak());
                        ui.label("File:");
                    }
                    
                    ui.separator();
                    
                    ui.label(format!(
                        "Nodes: {} | Connections: {}",
                        self.graph_editor.graph.nodes.len(),
                        self.graph_editor.graph.connections.len()
                    ));
                });
            });
        });

        // Right panel - properties
        egui::SidePanel::right("properties_panel")
            .min_width(280.0)
            .show(ctx, |ui| {
                ui.heading("Properties");
                ui.separator();

                if let Some(node_id) = self.selected_node {
                    if let Some(node) = self.graph_editor.graph.nodes.get_mut(node_id) {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("Node: {}", node.user_data.title()))
                                    .strong(),
                            );
                            if self.executing_node == Some(node_id) {
                                ui.spinner();
                            }
                        });
                        ui.separator();

                        match &mut node.user_data {
                            NodeData::InputSource { text } => {
                                ui.label("Input Text:");
                                ui.add(
                                    egui::TextEdit::multiline(text)
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(10)
                                        .hint_text("Enter your prompt here..."),
                                );
                            }
                            NodeData::ModelStep {
                                model_path,
                                system_prompt,
                                temperature,
                                context_length,
                            } => {
                                ui.label("Model Path:");
                                ui.add(
                                    egui::TextEdit::singleline(model_path)
                                        .hint_text("e.g., lmstudio-community/Meta-Llama-3-8B"),
                                );

                                ui.add_space(8.0);
                                ui.label("System Prompt:");
                                ui.add(
                                    egui::TextEdit::multiline(system_prompt)
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(4),
                                );

                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.label("Temperature:");
                                    ui.add(
                                        egui::Slider::new(temperature, 0.0..=2.0).step_by(0.1),
                                    );
                                });

                                ui.horizontal(|ui| {
                                    ui.label("Context:");
                                    ui.add(
                                        egui::Slider::new(context_length, 512..=32768)
                                            .logarithmic(true),
                                    );
                                });

                                // Show streaming output if this node is executing
                                if self.executing_node == Some(node_id)
                                    && !self.streaming_buffer.is_empty()
                                {
                                    ui.add_space(8.0);
                                    ui.label(
                                        egui::RichText::new("Output (streaming):")
                                            .color(egui::Color32::LIGHT_BLUE),
                                    );
                                    egui::ScrollArea::vertical()
                                        .max_height(150.0)
                                        .stick_to_bottom(true)
                                        .show(ui, |ui| {
                                            ui.add(
                                                egui::TextEdit::multiline(
                                                    &mut self.streaming_buffer.as_str(),
                                                )
                                                .desired_width(f32::INFINITY)
                                                .interactive(false)
                                                .font(egui::TextStyle::Monospace),
                                            );
                                        });
                                }

                                // Show last output if available
                                if let Some(output) = self.node_outputs.get(&node_id) {
                                    ui.add_space(8.0);
                                    ui.label(
                                        egui::RichText::new("Last Output:")
                                            .color(egui::Color32::GREEN),
                                    );
                                    egui::ScrollArea::vertical()
                                        .max_height(150.0)
                                        .show(ui, |ui| {
                                            ui.add(
                                                egui::TextEdit::multiline(&mut output.as_str())
                                                    .desired_width(f32::INFINITY)
                                                    .interactive(false)
                                                    .font(egui::TextStyle::Monospace),
                                            );
                                        });
                                }
                            }
                            NodeData::Modulator { template } => {
                                ui.label("Template:");
                                ui.label(
                                    egui::RichText::new("Use {{ input }} for the input text")
                                        .small()
                                        .color(egui::Color32::GRAY),
                                );
                                ui.add(
                                    egui::TextEdit::multiline(template)
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(8)
                                        .code_editor(),
                                );

                                // Show output if available
                                if let Some(output) = self.node_outputs.get(&node_id) {
                                    ui.add_space(8.0);
                                    ui.label(
                                        egui::RichText::new("Output:")
                                            .color(egui::Color32::GREEN),
                                    );
                                    ui.add(
                                        egui::TextEdit::multiline(&mut output.as_str())
                                            .desired_width(f32::INFINITY)
                                            .desired_rows(4)
                                            .interactive(false),
                                    );
                                }
                            }
                            NodeData::OutputSink { result } => {
                                ui.label("Result:");
                                egui::ScrollArea::vertical().show(ui, |ui| {
                                    ui.add(
                                        egui::TextEdit::multiline(result)
                                            .desired_width(f32::INFINITY)
                                            .desired_rows(15)
                                            .interactive(false)
                                            .font(egui::TextStyle::Monospace),
                                    );
                                });
                            }
                        }
                    } else {
                        self.selected_node = None;
                        ui.label("Select a node to edit properties");
                    }
                } else {
                    ui.label("Select a node to edit properties");
                    ui.add_space(16.0);
                    ui.label(egui::RichText::new("Tips:").strong().color(egui::Color32::GRAY));
                    ui.label("• Right-click canvas to add nodes");
                    ui.label("• Drag from output to input to connect");
                    ui.label("• Click a node to select it");
                    ui.label("• Press Delete to remove selected");
                }
            });

        // Bottom panel - log
        egui::TopBottomPanel::bottom("log_panel")
            .resizable(true)
            .min_height(60.0)
            .max_height(200.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("Log");
                    if ui.small_button("Clear").clicked() {
                        self.log.clear();
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for msg in &self.log {
                            ui.label(egui::RichText::new(msg).monospace().small());
                        }
                    });
            });

        // Central panel - graph editor
        egui::CentralPanel::default().show(ctx, |ui| {
            let graph_response = self.graph_editor.draw_graph_editor(
                ui,
                AllNodeTemplates,
                &mut self.graph_state,
                vec![],
            );

            self.handle_graph_response(graph_response);
        });

        // Request repaint while running
        if matches!(
            self.status,
            ExecutionStatus::Running | ExecutionStatus::LoadingModel(_)
        ) {
            ctx.request_repaint();
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        tracing::info!("App shutting down, cleaning up...");
        let _ = std::process::Command::new("lms")
            .arg("unload")
            .arg("--all")
            .spawn();
    }
}

// Helper functions

fn chrono_lite() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let hours = (now % 86400) / 3600;
    let minutes = (now % 3600) / 60;
    let seconds = now % 60;
    format!("{:02}:{:02}:{:02}", hours, minutes, seconds)
}

fn truncate(s: &str, max_len: usize) -> &str {
    if s.len() <= max_len {
        s
    } else {
        &s[..max_len]
    }
}
