//! Node graph state and operations

use std::collections::HashMap;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::gui::nodes::{DataType, NodeData, NodeTemplate};

/// Unique identifier for a node
pub type NodeId = Uuid;

/// Unique identifier for an input/output port
pub type PortId = Uuid;

/// A port (input or output) on a node
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Port {
    pub id: PortId,
    pub name: String,
    pub data_type: DataType,
}

/// A node in the graph
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    pub id: NodeId,
    pub data: NodeData,
    pub position: [f32; 2],
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
}

impl Node {
    pub fn new(template: NodeTemplate, position: [f32; 2]) -> Self {
        let data = NodeData::from_template(template);
        let (inputs, outputs) = Self::ports_for_template(template);

        Self {
            id: Uuid::new_v4(),
            data,
            position,
            inputs,
            outputs,
        }
    }

    fn ports_for_template(template: NodeTemplate) -> (Vec<Port>, Vec<Port>) {
        match template {
            NodeTemplate::InputSource => (
                vec![],
                vec![Port {
                    id: Uuid::new_v4(),
                    name: "output".to_string(),
                    data_type: DataType::Text,
                }],
            ),
            NodeTemplate::ModelStep => (
                vec![Port {
                    id: Uuid::new_v4(),
                    name: "input".to_string(),
                    data_type: DataType::Text,
                }],
                vec![Port {
                    id: Uuid::new_v4(),
                    name: "output".to_string(),
                    data_type: DataType::Text,
                }],
            ),
            NodeTemplate::Modulator => (
                vec![Port {
                    id: Uuid::new_v4(),
                    name: "input".to_string(),
                    data_type: DataType::Text,
                }],
                vec![Port {
                    id: Uuid::new_v4(),
                    name: "output".to_string(),
                    data_type: DataType::Text,
                }],
            ),
            NodeTemplate::OutputSink => (
                vec![Port {
                    id: Uuid::new_v4(),
                    name: "input".to_string(),
                    data_type: DataType::Text,
                }],
                vec![],
            ),
        }
    }
}

/// A connection between two ports
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Connection {
    pub from_node: NodeId,
    pub from_port: PortId,
    pub to_node: NodeId,
    pub to_port: PortId,
}

/// The workflow graph
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkflowGraph {
    pub nodes: HashMap<NodeId, Node>,
    pub connections: Vec<Connection>,
}

impl WorkflowGraph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_node(&mut self, template: NodeTemplate, position: [f32; 2]) -> NodeId {
        let node = Node::new(template, position);
        let id = node.id;
        self.nodes.insert(id, node);
        id
    }

    pub fn remove_node(&mut self, id: NodeId) {
        self.nodes.remove(&id);
        self.connections.retain(|c| c.from_node != id && c.to_node != id);
    }

    pub fn add_connection(
        &mut self,
        from_node: NodeId,
        from_port: PortId,
        to_node: NodeId,
        to_port: PortId,
    ) {
        // Remove existing connection to this input
        self.connections.retain(|c| !(c.to_node == to_node && c.to_port == to_port));

        self.connections.push(Connection {
            from_node,
            from_port,
            to_node,
            to_port,
        });
    }

    pub fn remove_connection(&mut self, to_node: NodeId, to_port: PortId) {
        self.connections.retain(|c| !(c.to_node == to_node && c.to_port == to_port));
    }

    /// Get topologically sorted node IDs for execution order
    pub fn execution_order(&self) -> Vec<NodeId> {
        let mut order = Vec::new();
        let mut visited = std::collections::HashSet::new();
        let mut temp_visited = std::collections::HashSet::new();

        fn visit(
            node_id: NodeId,
            graph: &WorkflowGraph,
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
            for conn in &graph.connections {
                if conn.to_node == node_id {
                    visit(conn.from_node, graph, visited, temp_visited, order);
                }
            }

            temp_visited.remove(&node_id);
            visited.insert(node_id);
            order.push(node_id);
        }

        for &node_id in self.nodes.keys() {
            visit(node_id, self, &mut visited, &mut temp_visited, &mut order);
        }

        order
    }

    /// Get the input value for a node's port
    pub fn get_input_source(&self, node_id: NodeId, port_id: PortId) -> Option<(NodeId, PortId)> {
        self.connections
            .iter()
            .find(|c| c.to_node == node_id && c.to_port == port_id)
            .map(|c| (c.from_node, c.from_port))
    }

    /// Get all connections from a specific node
    pub fn get_connections_from(&self, node_id: NodeId) -> Vec<&Connection> {
        self.connections
            .iter()
            .filter(|c| c.from_node == node_id)
            .collect()
    }

    /// Get all connections to a specific node
    pub fn get_connections_to(&self, node_id: NodeId) -> Vec<&Connection> {
        self.connections
            .iter()
            .filter(|c| c.to_node == node_id)
            .collect()
    }

    /// Check if a node exists in the graph
    pub fn has_node(&self, node_id: NodeId) -> bool {
        self.nodes.contains_key(&node_id)
    }

    /// Get the number of nodes in the graph
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Get the number of connections in the graph
    pub fn connection_count(&self) -> usize {
        self.connections.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ===== Node Creation Tests =====

    #[test]
    fn test_create_input_source_node() {
        let node = Node::new(NodeTemplate::InputSource, [100.0, 200.0]);
        assert_eq!(node.inputs.len(), 0);
        assert_eq!(node.outputs.len(), 1);
        assert_eq!(node.position, [100.0, 200.0]);
        assert!(matches!(node.data, NodeData::InputSource { .. }));
    }

    #[test]
    fn test_create_model_step_node() {
        let node = Node::new(NodeTemplate::ModelStep, [50.0, 50.0]);
        assert_eq!(node.inputs.len(), 1);
        assert_eq!(node.outputs.len(), 1);
        assert_eq!(node.inputs[0].data_type, DataType::Text);
        assert_eq!(node.outputs[0].data_type, DataType::Text);
        assert!(matches!(node.data, NodeData::ModelStep { .. }));
    }

    #[test]
    fn test_create_modulator_node() {
        let node = Node::new(NodeTemplate::Modulator, [0.0, 0.0]);
        assert_eq!(node.inputs.len(), 1);
        assert_eq!(node.outputs.len(), 1);
        assert!(matches!(node.data, NodeData::Modulator { .. }));
    }

    #[test]
    fn test_create_output_sink_node() {
        let node = Node::new(NodeTemplate::OutputSink, [300.0, 400.0]);
        assert_eq!(node.inputs.len(), 1);
        assert_eq!(node.outputs.len(), 0);
        assert!(matches!(node.data, NodeData::OutputSink { .. }));
    }

    // ===== Graph Add/Remove Tests =====

    #[test]
    fn test_add_node_to_graph() {
        let mut graph = WorkflowGraph::new();
        let id = graph.add_node(NodeTemplate::InputSource, [0.0, 0.0]);
        assert!(graph.has_node(id));
        assert_eq!(graph.node_count(), 1);
    }

    #[test]
    fn test_add_multiple_nodes() {
        let mut graph = WorkflowGraph::new();
        let id1 = graph.add_node(NodeTemplate::InputSource, [0.0, 0.0]);
        let id2 = graph.add_node(NodeTemplate::ModelStep, [100.0, 100.0]);
        let id3 = graph.add_node(NodeTemplate::OutputSink, [200.0, 200.0]);

        assert!(graph.has_node(id1));
        assert!(graph.has_node(id2));
        assert!(graph.has_node(id3));
        assert_eq!(graph.node_count(), 3);
    }

    #[test]
    fn test_remove_node() {
        let mut graph = WorkflowGraph::new();
        let id = graph.add_node(NodeTemplate::InputSource, [0.0, 0.0]);
        assert!(graph.has_node(id));

        graph.remove_node(id);
        assert!(!graph.has_node(id));
        assert_eq!(graph.node_count(), 0);
    }

    #[test]
    fn test_remove_node_removes_connections() {
        let mut graph = WorkflowGraph::new();
        let input = graph.add_node(NodeTemplate::InputSource, [0.0, 0.0]);
        let model = graph.add_node(NodeTemplate::ModelStep, [100.0, 100.0]);

        // Get the ports
        let input_output_port = graph.nodes[&input].outputs[0].id;
        let model_input_port = graph.nodes[&model].inputs[0].id;

        // Connect input -> model
        graph.add_connection(input, input_output_port, model, model_input_port);
        assert_eq!(graph.connection_count(), 1);

        // Remove input node - connection should be removed too
        graph.remove_node(input);
        assert_eq!(graph.connection_count(), 0);
    }

    #[test]
    fn test_remove_nonexistent_node() {
        let mut graph = WorkflowGraph::new();
        let fake_id = Uuid::new_v4();
        graph.remove_node(fake_id); // Should not panic
        assert_eq!(graph.node_count(), 0);
    }

    // ===== Connection Tests =====

    #[test]
    fn test_add_connection() {
        let mut graph = WorkflowGraph::new();
        let input = graph.add_node(NodeTemplate::InputSource, [0.0, 0.0]);
        let model = graph.add_node(NodeTemplate::ModelStep, [100.0, 100.0]);

        let input_output_port = graph.nodes[&input].outputs[0].id;
        let model_input_port = graph.nodes[&model].inputs[0].id;

        graph.add_connection(input, input_output_port, model, model_input_port);
        assert_eq!(graph.connection_count(), 1);
    }

    #[test]
    fn test_add_connection_replaces_existing() {
        let mut graph = WorkflowGraph::new();
        let input1 = graph.add_node(NodeTemplate::InputSource, [0.0, 0.0]);
        let input2 = graph.add_node(NodeTemplate::InputSource, [0.0, 100.0]);
        let model = graph.add_node(NodeTemplate::ModelStep, [100.0, 50.0]);

        let input1_output = graph.nodes[&input1].outputs[0].id;
        let input2_output = graph.nodes[&input2].outputs[0].id;
        let model_input = graph.nodes[&model].inputs[0].id;

        // Connect input1 -> model
        graph.add_connection(input1, input1_output, model, model_input);
        assert_eq!(graph.connection_count(), 1);

        // Connect input2 -> model (should replace input1 connection)
        graph.add_connection(input2, input2_output, model, model_input);
        assert_eq!(graph.connection_count(), 1);

        let source = graph.get_input_source(model, model_input);
        assert_eq!(source.map(|(n, _)| n), Some(input2));
    }

    #[test]
    fn test_remove_connection() {
        let mut graph = WorkflowGraph::new();
        let input = graph.add_node(NodeTemplate::InputSource, [0.0, 0.0]);
        let model = graph.add_node(NodeTemplate::ModelStep, [100.0, 100.0]);

        let input_output_port = graph.nodes[&input].outputs[0].id;
        let model_input_port = graph.nodes[&model].inputs[0].id;

        graph.add_connection(input, input_output_port, model, model_input_port);
        assert_eq!(graph.connection_count(), 1);

        graph.remove_connection(model, model_input_port);
        assert_eq!(graph.connection_count(), 0);
    }

    #[test]
    fn test_get_input_source() {
        let mut graph = WorkflowGraph::new();
        let input = graph.add_node(NodeTemplate::InputSource, [0.0, 0.0]);
        let model = graph.add_node(NodeTemplate::ModelStep, [100.0, 100.0]);

        let input_output_port = graph.nodes[&input].outputs[0].id;
        let model_input_port = graph.nodes[&model].inputs[0].id;

        // No connection yet
        assert!(graph.get_input_source(model, model_input_port).is_none());

        // Add connection
        graph.add_connection(input, input_output_port, model, model_input_port);
        let source = graph.get_input_source(model, model_input_port);
        assert_eq!(source, Some((input, input_output_port)));
    }

    #[test]
    fn test_get_connections_from() {
        let mut graph = WorkflowGraph::new();
        let input = graph.add_node(NodeTemplate::InputSource, [0.0, 0.0]);
        let model1 = graph.add_node(NodeTemplate::ModelStep, [100.0, 0.0]);
        let model2 = graph.add_node(NodeTemplate::ModelStep, [100.0, 100.0]);

        let input_output = graph.nodes[&input].outputs[0].id;
        let model1_input = graph.nodes[&model1].inputs[0].id;
        let model2_input = graph.nodes[&model2].inputs[0].id;

        graph.add_connection(input, input_output, model1, model1_input);
        graph.add_connection(input, input_output, model2, model2_input);

        let connections = graph.get_connections_from(input);
        assert_eq!(connections.len(), 2);
    }

    #[test]
    fn test_get_connections_to() {
        let mut graph = WorkflowGraph::new();
        let input1 = graph.add_node(NodeTemplate::InputSource, [0.0, 0.0]);
        let input2 = graph.add_node(NodeTemplate::InputSource, [0.0, 100.0]);
        let model = graph.add_node(NodeTemplate::ModelStep, [100.0, 50.0]);

        let input1_output = graph.nodes[&input1].outputs[0].id;
        let _input2_output = graph.nodes[&input2].outputs[0].id;
        let model_input = graph.nodes[&model].inputs[0].id;

        // Only one connection allowed per input port
        graph.add_connection(input1, input1_output, model, model_input);

        let connections = graph.get_connections_to(model);
        assert_eq!(connections.len(), 1);
    }

    // ===== Topological Sort Tests =====

    #[test]
    fn test_execution_order_empty() {
        let graph = WorkflowGraph::new();
        let order = graph.execution_order();
        assert!(order.is_empty());
    }

    #[test]
    fn test_execution_order_single_node() {
        let mut graph = WorkflowGraph::new();
        let id = graph.add_node(NodeTemplate::InputSource, [0.0, 0.0]);
        let order = graph.execution_order();
        assert_eq!(order, vec![id]);
    }

    #[test]
    fn test_execution_order_linear() {
        let mut graph = WorkflowGraph::new();
        let input = graph.add_node(NodeTemplate::InputSource, [0.0, 0.0]);
        let model = graph.add_node(NodeTemplate::ModelStep, [100.0, 0.0]);
        let output = graph.add_node(NodeTemplate::OutputSink, [200.0, 0.0]);

        // Connect: input -> model -> output
        let input_output = graph.nodes[&input].outputs[0].id;
        let model_input = graph.nodes[&model].inputs[0].id;
        let model_output = graph.nodes[&model].outputs[0].id;
        let output_input = graph.nodes[&output].inputs[0].id;

        graph.add_connection(input, input_output, model, model_input);
        graph.add_connection(model, model_output, output, output_input);

        let order = graph.execution_order();
        assert_eq!(order.len(), 3);
        // Input should come first, output should come last
        assert_eq!(order[0], input);
        assert_eq!(order[2], output);
    }

    #[test]
    fn test_execution_order_branching() {
        let mut graph = WorkflowGraph::new();
        let input = graph.add_node(NodeTemplate::InputSource, [0.0, 0.0]);
        let model1 = graph.add_node(NodeTemplate::ModelStep, [100.0, -50.0]);
        let model2 = graph.add_node(NodeTemplate::ModelStep, [100.0, 50.0]);

        // Connect: input -> model1
        //          input -> model2 (both parallel)
        let input_output = graph.nodes[&input].outputs[0].id;
        let model1_input = graph.nodes[&model1].inputs[0].id;
        let model2_input = graph.nodes[&model2].inputs[0].id;

        graph.add_connection(input, input_output, model1, model1_input);
        graph.add_connection(input, input_output, model2, model2_input);

        let order = graph.execution_order();
        assert_eq!(order.len(), 3);
        // Input should come first
        assert_eq!(order[0], input);
        // model1 and model2 should be after input
        assert!(order[1] == model1 || order[1] == model2);
        assert!(order[2] == model1 || order[2] == model2);
    }

    #[test]
    fn test_execution_order_with_cycle() {
        let mut graph = WorkflowGraph::new();
        let node1 = graph.add_node(NodeTemplate::ModelStep, [0.0, 0.0]);
        let node2 = graph.add_node(NodeTemplate::ModelStep, [100.0, 0.0]);

        // Create a cycle: node1 -> node2 -> node1
        let node1_output = graph.nodes[&node1].outputs[0].id;
        let node1_input = graph.nodes[&node1].inputs[0].id;
        let node2_output = graph.nodes[&node2].outputs[0].id;
        let node2_input = graph.nodes[&node2].inputs[0].id;

        graph.add_connection(node1, node1_output, node2, node2_input);
        graph.add_connection(node2, node2_output, node1, node1_input);

        let order = graph.execution_order();
        // Should still return both nodes, but cycle handling depends on implementation
        assert_eq!(order.len(), 2);
    }

    #[test]
    fn test_execution_order_disconnected() {
        let mut graph = WorkflowGraph::new();
        let node1 = graph.add_node(NodeTemplate::InputSource, [0.0, 0.0]);
        let node2 = graph.add_node(NodeTemplate::InputSource, [100.0, 0.0]);
        let node3 = graph.add_node(NodeTemplate::InputSource, [200.0, 0.0]);

        let order = graph.execution_order();
        assert_eq!(order.len(), 3);
        // All nodes should be in the order
        assert!(order.contains(&node1));
        assert!(order.contains(&node2));
        assert!(order.contains(&node3));
    }

    // ===== Graph Structure Tests =====

    #[test]
    fn test_default_graph() {
        let graph: WorkflowGraph = Default::default();
        assert_eq!(graph.node_count(), 0);
        assert_eq!(graph.connection_count(), 0);
    }

    #[test]
    fn test_new_graph() {
        let graph = WorkflowGraph::new();
        assert_eq!(graph.node_count(), 0);
        assert_eq!(graph.connection_count(), 0);
    }

    #[test]
    fn test_node_ids_are_unique() {
        let mut graph = WorkflowGraph::new();
        let id1 = graph.add_node(NodeTemplate::InputSource, [0.0, 0.0]);
        let id2 = graph.add_node(NodeTemplate::InputSource, [100.0, 0.0]);
        assert_ne!(id1, id2);
    }

    #[test]
    fn test_port_ids_are_unique() {
        let node = Node::new(NodeTemplate::ModelStep, [0.0, 0.0]);
        assert_ne!(node.inputs[0].id, node.outputs[0].id);
    }

    // ===== Serialization Tests =====

    #[test]
    fn test_graph_serialization() {
        let mut graph = WorkflowGraph::new();
        let input = graph.add_node(NodeTemplate::InputSource, [0.0, 0.0]);
        let model = graph.add_node(NodeTemplate::ModelStep, [100.0, 100.0]);

        let input_output = graph.nodes[&input].outputs[0].id;
        let model_input = graph.nodes[&model].inputs[0].id;
        graph.add_connection(input, input_output, model, model_input);

        let serialized = serde_json::to_string(&graph).unwrap();
        let deserialized: WorkflowGraph = serde_json::from_str(&serialized).unwrap();

        assert_eq!(deserialized.node_count(), 2);
        assert_eq!(deserialized.connection_count(), 1);
    }

    #[test]
    fn test_node_serialization() {
        let node = Node::new(NodeTemplate::InputSource, [10.0, 20.0]);
        let serialized = serde_json::to_string(&node).unwrap();
        let deserialized: Node = serde_json::from_str(&serialized).unwrap();

        assert_eq!(node.id, deserialized.id);
        assert_eq!(node.position, deserialized.position);
        assert_eq!(node.inputs.len(), deserialized.inputs.len());
        assert_eq!(node.outputs.len(), deserialized.outputs.len());
    }
}
