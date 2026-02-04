//! egui_node_graph2 trait implementations for LocalChain

use eframe::egui;
use egui_node_graph2::{
    AnyParameterId, DataTypeTrait, Graph, InputParamKind, NodeDataTrait, NodeId, NodeResponse,
    NodeTemplateIter, NodeTemplateTrait, UserResponseTrait, WidgetValueTrait,
};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

use crate::gui::nodes::{DataType, NodeData, NodeTemplate};

// ============================================================================
// NodeTemplateIter Implementation
// ============================================================================

/// Struct that provides all available node templates
pub struct AllNodeTemplates;

impl NodeTemplateIter for AllNodeTemplates {
    type Item = NodeTemplate;

    fn all_kinds(&self) -> Vec<Self::Item> {
        vec![
            NodeTemplate::InputSource,
            NodeTemplate::ModelStep,
            NodeTemplate::Modulator,
            NodeTemplate::OutputSink,
        ]
    }
}

/// User state passed to graph operations
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct GraphUserState {
    /// Currently active/executing node
    #[serde(skip)]
    pub active_node: Option<NodeId>,
    /// Available models (populated from lms ls)
    pub available_models: Vec<String>,
}

/// Value types for node input parameters
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum NodeValueType {
    Text(String),
    Float(f32),
    Integer(i32),
}

impl Default for NodeValueType {
    fn default() -> Self {
        NodeValueType::Text(String::new())
    }
}

/// Custom response type for node interactions
#[derive(Debug, Clone)]
pub enum NodeGraphResponse {
    /// User changed a parameter
    ParameterChanged { node_id: NodeId, param: String },
    /// User requested to run this node
    RunNode(NodeId),
}

// Implement UserResponseTrait for our custom response
// Requires Clone + Debug which we derive above
impl UserResponseTrait for NodeGraphResponse {}

/// Category for node finder
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeCategory {
    Input,
    Processing,
    Output,
}

impl ToString for NodeCategory {
    fn to_string(&self) -> String {
        match self {
            NodeCategory::Input => "Input".to_string(),
            NodeCategory::Processing => "Processing".to_string(),
            NodeCategory::Output => "Output".to_string(),
        }
    }
}

// Implement CategoryTrait for NodeCategory
impl egui_node_graph2::CategoryTrait for NodeCategory {
    fn name(&self) -> String {
        self.to_string()
    }
}

// ============================================================================
// DataTypeTrait Implementation
// ============================================================================

impl DataTypeTrait<GraphUserState> for DataType {
    fn data_type_color(&self, _user_state: &mut GraphUserState) -> egui::Color32 {
        match self {
            DataType::Text => egui::Color32::from_rgb(100, 200, 100),
            DataType::ModelConfig => egui::Color32::from_rgb(200, 100, 200),
        }
    }

    fn name(&self) -> Cow<str> {
        match self {
            DataType::Text => Cow::Borrowed("Text"),
            DataType::ModelConfig => Cow::Borrowed("Config"),
        }
    }
}

// ============================================================================
// WidgetValueTrait Implementation
// ============================================================================

impl WidgetValueTrait for NodeValueType {
    type Response = NodeGraphResponse;
    type UserState = GraphUserState;
    type NodeData = NodeData;

    fn value_widget(
        &mut self,
        param_name: &str,
        node_id: NodeId,
        ui: &mut egui::Ui,
        _user_state: &mut Self::UserState,
        _node_data: &Self::NodeData,
    ) -> Vec<Self::Response> {
        let mut responses = Vec::new();

        ui.horizontal(|ui| {
            ui.label(param_name);
            match self {
                NodeValueType::Text(ref mut text) => {
                    if ui.text_edit_singleline(text).changed() {
                        responses.push(NodeGraphResponse::ParameterChanged {
                            node_id,
                            param: param_name.to_string(),
                        });
                    }
                }
                NodeValueType::Float(ref mut val) => {
                    if ui.add(egui::DragValue::new(val).speed(0.01)).changed() {
                        responses.push(NodeGraphResponse::ParameterChanged {
                            node_id,
                            param: param_name.to_string(),
                        });
                    }
                }
                NodeValueType::Integer(ref mut val) => {
                    if ui.add(egui::DragValue::new(val)).changed() {
                        responses.push(NodeGraphResponse::ParameterChanged {
                            node_id,
                            param: param_name.to_string(),
                        });
                    }
                }
            }
        });

        responses
    }

    fn value_widget_connected(
        &mut self,
        param_name: &str,
        _node_id: NodeId,
        ui: &mut egui::Ui,
        _user_state: &mut Self::UserState,
        _node_data: &Self::NodeData,
    ) -> Vec<Self::Response> {
        ui.label(param_name);
        vec![]
    }
}

// ============================================================================
// NodeDataTrait Implementation
// ============================================================================

impl NodeDataTrait for NodeData {
    type Response = NodeGraphResponse;
    type UserState = GraphUserState;
    type DataType = DataType;
    type ValueType = NodeValueType;

    fn bottom_ui(
        &self,
        ui: &mut egui::Ui,
        node_id: NodeId,
        _graph: &Graph<Self, Self::DataType, Self::ValueType>,
        user_state: &mut Self::UserState,
    ) -> Vec<NodeResponse<Self::Response, Self>> {
        let mut responses = Vec::new();

        match self {
            NodeData::InputSource { text } => {
                ui.label(format!("{} chars", text.len()));
            }
            NodeData::ModelStep {
                model_path,
                temperature,
                ..
            } => {
                let model_name = model_path.split('/').last().unwrap_or("No model");
                ui.label(format!("{} (T={:.1})", model_name, temperature));
            }
            NodeData::Modulator { template } => {
                let preview = if template.len() > 20 {
                    format!("{}...", &template[..20])
                } else {
                    template.clone()
                };
                ui.label(preview);
            }
            NodeData::OutputSink { result } => {
                if !result.is_empty() {
                    ui.label(format!("{} chars output", result.len()));
                }
            }
        }

        // Show "Run" button for executable nodes
        if matches!(self, NodeData::ModelStep { .. }) {
            if ui.small_button("▶ Run").clicked() {
                responses.push(NodeResponse::User(NodeGraphResponse::RunNode(node_id)));
            }
        }

        // Highlight if this is the active node
        if user_state.active_node == Some(node_id) {
            ui.colored_label(egui::Color32::GREEN, "● Running");
        }

        responses
    }

    fn top_bar_ui(
        &self,
        _ui: &mut egui::Ui,
        _node_id: NodeId,
        _graph: &Graph<Self, Self::DataType, Self::ValueType>,
        _user_state: &mut Self::UserState,
    ) -> Vec<NodeResponse<Self::Response, Self>> {
        vec![]
    }

    fn output_ui(
        &self,
        _ui: &mut egui::Ui,
        _node_id: NodeId,
        _graph: &Graph<Self, Self::DataType, Self::ValueType>,
        _user_state: &mut Self::UserState,
        _param_name: &str,
    ) -> Vec<NodeResponse<Self::Response, Self>> {
        vec![]
    }

    fn titlebar_color(
        &self,
        _ui: &egui::Ui,
        _node_id: NodeId,
        _graph: &Graph<Self, Self::DataType, Self::ValueType>,
        _user_state: &mut Self::UserState,
    ) -> Option<egui::Color32> {
        Some(self.color())
    }

    fn separator(
        &self,
        ui: &mut egui::Ui,
        _node_id: NodeId,
        _param_id: AnyParameterId,
        _graph: &Graph<Self, Self::DataType, Self::ValueType>,
        _user_state: &mut Self::UserState,
    ) {
        ui.separator();
    }

    fn can_delete(
        &self,
        _node_id: NodeId,
        _graph: &Graph<Self, Self::DataType, Self::ValueType>,
        _user_state: &mut Self::UserState,
    ) -> bool {
        true
    }
}

// ============================================================================
// NodeTemplateTrait Implementation
// ============================================================================

impl NodeTemplateTrait for NodeTemplate {
    type NodeData = NodeData;
    type DataType = DataType;
    type ValueType = NodeValueType;
    type UserState = GraphUserState;
    type CategoryType = NodeCategory;

    fn node_finder_label(&self, _user_state: &mut Self::UserState) -> Cow<str> {
        Cow::Borrowed(match self {
            NodeTemplate::InputSource => "Input Source",
            NodeTemplate::ModelStep => "Model Step",
            NodeTemplate::Modulator => "Modulator",
            NodeTemplate::OutputSink => "Output Sink",
        })
    }

    fn node_finder_categories(&self, _user_state: &mut Self::UserState) -> Vec<Self::CategoryType> {
        match self {
            NodeTemplate::InputSource => vec![NodeCategory::Input],
            NodeTemplate::ModelStep => vec![NodeCategory::Processing],
            NodeTemplate::Modulator => vec![NodeCategory::Processing],
            NodeTemplate::OutputSink => vec![NodeCategory::Output],
        }
    }

    fn node_graph_label(&self, _user_state: &mut Self::UserState) -> String {
        match self {
            NodeTemplate::InputSource => "Input".to_string(),
            NodeTemplate::ModelStep => "Model".to_string(),
            NodeTemplate::Modulator => "Modulator".to_string(),
            NodeTemplate::OutputSink => "Output".to_string(),
        }
    }

    fn user_data(&self, _user_state: &mut Self::UserState) -> Self::NodeData {
        NodeData::from_template(*self)
    }

    fn build_node(
        &self,
        graph: &mut Graph<Self::NodeData, Self::DataType, Self::ValueType>,
        _user_state: &mut Self::UserState,
        node_id: NodeId,
    ) {
        match self {
            NodeTemplate::InputSource => {
                // Output only - produces text
                graph.add_output_param(node_id, "output".to_string(), DataType::Text);
            }
            NodeTemplate::ModelStep => {
                // Input: text to process
                graph.add_input_param(
                    node_id,
                    "input".to_string(),
                    DataType::Text,
                    NodeValueType::Text(String::new()),
                    InputParamKind::ConnectionOrConstant,
                    true,
                );
                // Output: generated text
                graph.add_output_param(node_id, "output".to_string(), DataType::Text);
            }
            NodeTemplate::Modulator => {
                // Input: text to transform
                graph.add_input_param(
                    node_id,
                    "input".to_string(),
                    DataType::Text,
                    NodeValueType::Text(String::new()),
                    InputParamKind::ConnectionOrConstant,
                    true,
                );
                // Output: transformed text
                graph.add_output_param(node_id, "output".to_string(), DataType::Text);
            }
            NodeTemplate::OutputSink => {
                // Input only - consumes text
                graph.add_input_param(
                    node_id,
                    "input".to_string(),
                    DataType::Text,
                    NodeValueType::Text(String::new()),
                    InputParamKind::ConnectionOrConstant,
                    true,
                );
            }
        }
    }
}

// ============================================================================
// Type Aliases
// ============================================================================

/// Type alias for the LocalChain graph editor state
pub type LocalChainEditor = egui_node_graph2::GraphEditorState<
    NodeData,
    DataType,
    NodeValueType,
    NodeTemplate,
    GraphUserState,
>;

/// Type alias for the graph response
pub type LocalChainGraphResponse = egui_node_graph2::GraphResponse<NodeGraphResponse, NodeData>;
