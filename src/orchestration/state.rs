//! Chain execution state management

use std::collections::HashMap;
use crate::gui::graph::NodeId;

/// Holds the execution state of a chain
#[derive(Debug, Default)]
pub struct ChainState {
    /// Output values from completed nodes
    outputs: HashMap<NodeId, String>,
}

impl ChainState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the output value for a node
    pub fn set_output(&mut self, node_id: NodeId, value: String) {
        self.outputs.insert(node_id, value);
    }

    /// Get the output value for a node
    pub fn get_output(&self, node_id: NodeId) -> Option<&String> {
        self.outputs.get(&node_id)
    }

    /// Check if a node has completed
    pub fn is_complete(&self, node_id: NodeId) -> bool {
        self.outputs.contains_key(&node_id)
    }

    /// Clear all state
    pub fn clear(&mut self) {
        self.outputs.clear();
    }

    /// Get all outputs
    pub fn all_outputs(&self) -> &HashMap<NodeId, String> {
        &self.outputs
    }
}
