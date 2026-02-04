//! Node type definitions for the workflow graph

use eframe::egui;
use serde::{Deserialize, Serialize};

/// Data types that flow between nodes
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DataType {
    Text,
    ModelConfig,
}

impl DataType {
    pub fn color(&self) -> egui::Color32 {
        match self {
            DataType::Text => egui::Color32::from_rgb(100, 200, 100),
            DataType::ModelConfig => egui::Color32::from_rgb(200, 100, 200),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            DataType::Text => "Text",
            DataType::ModelConfig => "Config",
        }
    }
}

/// Value types for node parameters
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ValueType {
    Text(String),
    Float(f32),
    Integer(i32),
    Bool(bool),
}

impl Default for ValueType {
    fn default() -> Self {
        ValueType::Text(String::new())
    }
}

/// Node template types for the node finder
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NodeTemplate {
    InputSource,
    ModelStep,
    Modulator,
    OutputSink,
}

impl NodeTemplate {
    pub fn label(&self) -> &'static str {
        match self {
            NodeTemplate::InputSource => "Input Source",
            NodeTemplate::ModelStep => "Model Step",
            NodeTemplate::Modulator => "Modulator",
            NodeTemplate::OutputSink => "Output",
        }
    }

    pub fn all() -> Vec<NodeTemplate> {
        vec![
            NodeTemplate::InputSource,
            NodeTemplate::ModelStep,
            NodeTemplate::Modulator,
            NodeTemplate::OutputSink,
        ]
    }
}

/// Data stored in each node
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum NodeData {
    InputSource {
        text: String,
    },
    ModelStep {
        model_path: String,
        system_prompt: String,
        temperature: f32,
        context_length: usize,
    },
    Modulator {
        template: String,
    },
    OutputSink {
        result: String,
    },
}

impl NodeData {
    pub fn from_template(template: NodeTemplate) -> Self {
        match template {
            NodeTemplate::InputSource => NodeData::InputSource {
                text: String::new(),
            },
            NodeTemplate::ModelStep => NodeData::ModelStep {
                model_path: String::new(),
                system_prompt: "You are a helpful assistant.".to_string(),
                temperature: 0.7,
                context_length: 4096,
            },
            NodeTemplate::Modulator => NodeData::Modulator {
                template: "{{ input }}".to_string(),
            },
            NodeTemplate::OutputSink => NodeData::OutputSink {
                result: String::new(),
            },
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            NodeData::InputSource { .. } => "Input",
            NodeData::ModelStep { .. } => "Model",
            NodeData::Modulator { .. } => "Modulator",
            NodeData::OutputSink { .. } => "Output",
        }
    }

    pub fn color(&self) -> egui::Color32 {
        match self {
            NodeData::InputSource { .. } => egui::Color32::from_rgb(70, 130, 180),
            NodeData::ModelStep { .. } => egui::Color32::from_rgb(180, 100, 70),
            NodeData::Modulator { .. } => egui::Color32::from_rgb(130, 180, 70),
            NodeData::OutputSink { .. } => egui::Color32::from_rgb(180, 70, 130),
        }
    }

    /// Get the default system prompt for ModelStep
    pub fn default_system_prompt() -> &'static str {
        "You are a helpful assistant."
    }

    /// Get the default template for Modulator
    pub fn default_template() -> &'static str {
        "{{ input }}"
    }

    /// Get the default temperature for ModelStep
    pub fn default_temperature() -> f32 {
        0.7
    }

    /// Get the default context length for ModelStep
    pub fn default_context_length() -> usize {
        4096
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ===== DataType Tests =====

    #[test]
    fn test_data_type_name() {
        assert_eq!(DataType::Text.name(), "Text");
        assert_eq!(DataType::ModelConfig.name(), "Config");
    }

    #[test]
    fn test_data_type_equality() {
        assert_eq!(DataType::Text, DataType::Text);
        assert_eq!(DataType::ModelConfig, DataType::ModelConfig);
        assert_ne!(DataType::Text, DataType::ModelConfig);
    }

    #[test]
    fn test_data_type_clone() {
        let dt = DataType::Text;
        let cloned = dt;
        assert_eq!(dt, cloned);
    }

    // ===== ValueType Tests =====

    #[test]
    fn test_value_type_default() {
        let default: ValueType = Default::default();
        assert_eq!(default, ValueType::Text(String::new()));
    }

    #[test]
    fn test_value_type_variants() {
        let text = ValueType::Text("hello".to_string());
        let float = ValueType::Float(3.14);
        let int = ValueType::Integer(42);
        let bool_val = ValueType::Bool(true);

        assert_eq!(text, ValueType::Text("hello".to_string()));
        assert_eq!(float, ValueType::Float(3.14));
        assert_eq!(int, ValueType::Integer(42));
        assert_eq!(bool_val, ValueType::Bool(true));
    }

    #[test]
    fn test_value_type_clone() {
        let text = ValueType::Text("test".to_string());
        let cloned = text.clone();
        assert_eq!(text, cloned);
    }

    // ===== NodeTemplate Tests =====

    #[test]
    fn test_node_template_label() {
        assert_eq!(NodeTemplate::InputSource.label(), "Input Source");
        assert_eq!(NodeTemplate::ModelStep.label(), "Model Step");
        assert_eq!(NodeTemplate::Modulator.label(), "Modulator");
        assert_eq!(NodeTemplate::OutputSink.label(), "Output");
    }

    #[test]
    fn test_node_template_all() {
        let all = NodeTemplate::all();
        assert_eq!(all.len(), 4);
        assert!(all.contains(&NodeTemplate::InputSource));
        assert!(all.contains(&NodeTemplate::ModelStep));
        assert!(all.contains(&NodeTemplate::Modulator));
        assert!(all.contains(&NodeTemplate::OutputSink));
    }

    #[test]
    fn test_node_template_equality() {
        assert_eq!(NodeTemplate::InputSource, NodeTemplate::InputSource);
        assert_ne!(NodeTemplate::InputSource, NodeTemplate::ModelStep);
    }

    #[test]
    fn test_node_template_copy() {
        let template = NodeTemplate::InputSource;
        let copied = template;
        // template is still valid because it implements Copy
        assert_eq!(template, NodeTemplate::InputSource);
        assert_eq!(copied, NodeTemplate::InputSource);
    }

    // ===== NodeData::from_template Tests =====

    #[test]
    fn test_from_template_input_source() {
        let data = NodeData::from_template(NodeTemplate::InputSource);
        match data {
            NodeData::InputSource { text } => {
                assert_eq!(text, "");
            }
            _ => panic!("Expected InputSource variant"),
        }
    }

    #[test]
    fn test_from_template_model_step() {
        let data = NodeData::from_template(NodeTemplate::ModelStep);
        match data {
            NodeData::ModelStep {
                model_path,
                system_prompt,
                temperature,
                context_length,
            } => {
                assert_eq!(model_path, "");
                assert_eq!(system_prompt, "You are a helpful assistant.");
                assert_eq!(temperature, 0.7);
                assert_eq!(context_length, 4096);
            }
            _ => panic!("Expected ModelStep variant"),
        }
    }

    #[test]
    fn test_from_template_modulator() {
        let data = NodeData::from_template(NodeTemplate::Modulator);
        match data {
            NodeData::Modulator { template } => {
                assert_eq!(template, "{{ input }}");
            }
            _ => panic!("Expected Modulator variant"),
        }
    }

    #[test]
    fn test_from_template_output_sink() {
        let data = NodeData::from_template(NodeTemplate::OutputSink);
        match data {
            NodeData::OutputSink { result } => {
                assert_eq!(result, "");
            }
            _ => panic!("Expected OutputSink variant"),
        }
    }

    // ===== NodeData::title Tests =====

    #[test]
    fn test_node_data_title() {
        let input = NodeData::InputSource { text: String::new() };
        assert_eq!(input.title(), "Input");

        let model = NodeData::ModelStep {
            model_path: String::new(),
            system_prompt: String::new(),
            temperature: 0.0,
            context_length: 0,
        };
        assert_eq!(model.title(), "Model");

        let modulator = NodeData::Modulator {
            template: String::new(),
        };
        assert_eq!(modulator.title(), "Modulator");

        let output = NodeData::OutputSink { result: String::new() };
        assert_eq!(output.title(), "Output");
    }

    // ===== NodeData Default Constants Tests =====

    #[test]
    fn test_default_system_prompt() {
        assert_eq!(
            NodeData::default_system_prompt(),
            "You are a helpful assistant."
        );
    }

    #[test]
    fn test_default_template() {
        assert_eq!(NodeData::default_template(), "{{ input }}");
    }

    #[test]
    fn test_default_temperature() {
        assert_eq!(NodeData::default_temperature(), 0.7);
    }

    #[test]
    fn test_default_context_length() {
        assert_eq!(NodeData::default_context_length(), 4096);
    }

    // ===== NodeData Manipulation Tests =====

    #[test]
    fn test_modify_input_source() {
        let mut data = NodeData::InputSource {
            text: "initial".to_string(),
        };
        if let NodeData::InputSource { ref mut text } = data {
            text.push_str(" modified");
        }
        assert_eq!(data, NodeData::InputSource {
            text: "initial modified".to_string(),
        });
    }

    #[test]
    fn test_modify_model_step() {
        let mut data = NodeData::ModelStep {
            model_path: "/path/to/model".to_string(),
            system_prompt: "System prompt".to_string(),
            temperature: 0.5,
            context_length: 2048,
        };

        if let NodeData::ModelStep {
            ref mut temperature,
            ref mut context_length,
            ..
        } = data
        {
            *temperature = 0.9;
            *context_length = 8192;
        }

        assert_eq!(data, NodeData::ModelStep {
            model_path: "/path/to/model".to_string(),
            system_prompt: "System prompt".to_string(),
            temperature: 0.9,
            context_length: 8192,
        });
    }

    #[test]
    fn test_modify_modulator() {
        let mut data = NodeData::Modulator {
            template: "{{ input }}".to_string(),
        };
        if let NodeData::Modulator { ref mut template } = data {
            template.push_str("\nAdditional text");
        }
        assert!(matches!(data, NodeData::Modulator { template } if template.contains("Additional")));
    }

    #[test]
    fn test_modify_output_sink() {
        let mut data = NodeData::OutputSink {
            result: "partial".to_string(),
        };
        if let NodeData::OutputSink { ref mut result } = data {
            result.push_str(" result");
        }
        assert_eq!(data, NodeData::OutputSink {
            result: "partial result".to_string(),
        });
    }

    // ===== Serialization Tests =====

    #[test]
    fn test_serialize_data_type() {
        let text = DataType::Text;
        let serialized = serde_json::to_string(&text).unwrap();
        assert!(serialized.contains("Text"));

        let config = DataType::ModelConfig;
        let serialized = serde_json::to_string(&config).unwrap();
        assert!(serialized.contains("ModelConfig"));
    }

    #[test]
    fn test_deserialize_data_type() {
        let text: DataType = serde_json::from_str("\"Text\"").unwrap();
        assert_eq!(text, DataType::Text);

        let config: DataType = serde_json::from_str("\"ModelConfig\"").unwrap();
        assert_eq!(config, DataType::ModelConfig);
    }

    #[test]
    fn test_serialize_value_type() {
        let text = ValueType::Text("hello".to_string());
        let serialized = serde_json::to_string(&text).unwrap();
        let deserialized: ValueType = serde_json::from_str(&serialized).unwrap();
        assert_eq!(text, deserialized);
    }

    #[test]
    fn test_serialize_node_template() {
        let template = NodeTemplate::ModelStep;
        let serialized = serde_json::to_string(&template).unwrap();
        let deserialized: NodeTemplate = serde_json::from_str(&serialized).unwrap();
        assert_eq!(template, deserialized);
    }

    #[test]
    fn test_serialize_node_data_input_source() {
        let data = NodeData::InputSource {
            text: "test input".to_string(),
        };
        let serialized = serde_json::to_string(&data).unwrap();
        let deserialized: NodeData = serde_json::from_str(&serialized).unwrap();
        assert_eq!(data, deserialized);
    }

    #[test]
    fn test_serialize_node_data_model_step() {
        let data = NodeData::ModelStep {
            model_path: "/model.gguf".to_string(),
            system_prompt: "Be helpful".to_string(),
            temperature: 0.8,
            context_length: 4096,
        };
        let serialized = serde_json::to_string(&data).unwrap();
        let deserialized: NodeData = serde_json::from_str(&serialized).unwrap();
        assert_eq!(data, deserialized);
    }

    #[test]
    fn test_serialize_node_data_modulator() {
        let data = NodeData::Modulator {
            template: "Template {{ input }}".to_string(),
        };
        let serialized = serde_json::to_string(&data).unwrap();
        let deserialized: NodeData = serde_json::from_str(&serialized).unwrap();
        assert_eq!(data, deserialized);
    }

    #[test]
    fn test_serialize_node_data_output_sink() {
        let data = NodeData::OutputSink {
            result: "output result".to_string(),
        };
        let serialized = serde_json::to_string(&data).unwrap();
        let deserialized: NodeData = serde_json::from_str(&serialized).unwrap();
        assert_eq!(data, deserialized);
    }

    // ===== NodeData Clone Tests =====

    #[test]
    fn test_node_data_clone() {
        let original = NodeData::ModelStep {
            model_path: "/model".to_string(),
            system_prompt: "prompt".to_string(),
            temperature: 0.5,
            context_length: 2048,
        };
        let cloned = original.clone();
        assert_eq!(original, cloned);
    }
}
