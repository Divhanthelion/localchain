//! Workflow serialization support for LocalChain

use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::gui::graph_traits::{GraphUserState, LocalChainEditor};

/// The file extension for LocalChain workflow files
pub const WORKFLOW_EXTENSION: &str = "localchain";

/// Wrapper struct for serializing the graph editor state
/// This wraps the LocalChainEditor to provide a versioned serialization format
#[derive(Clone, Serialize, Deserialize)]
pub struct WorkflowFile {
    /// Version of the workflow format
    pub version: String,
    /// The graph editor state
    pub graph_editor: LocalChainEditor,
    /// User state (excluding ephemeral fields)
    pub user_state: GraphUserState,
}

impl WorkflowFile {
    /// Current workflow format version
    pub const CURRENT_VERSION: &'static str = "1.0.0";

    /// Create a new workflow file from the current editor state
    pub fn new(graph_editor: &LocalChainEditor, user_state: &GraphUserState) -> Self {
        Self {
            version: Self::CURRENT_VERSION.to_string(),
            graph_editor: graph_editor.clone(),
            user_state: user_state.clone(),
        }
    }

    /// Save the workflow to a file
    pub fn save_to_file(&self, path: impl AsRef<Path>) -> anyhow::Result<()> {
        let path = path.as_ref();
        
        // Serialize to JSON with pretty printing
        let json = serde_json::to_string_pretty(self)?;
        
        // Write to file
        std::fs::write(path, json)?;
        
        Ok(())
    }

    /// Load a workflow from a file
    pub fn load_from_file(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let path = path.as_ref();
        
        // Read file contents
        let contents = std::fs::read_to_string(path)?;
        
        // Parse JSON
        let workflow: WorkflowFile = serde_json::from_str(&contents)?;
        
        // Validate version (future: handle version migrations)
        tracing::info!("Loaded workflow version: {}", workflow.version);
        
        Ok(workflow)
    }

    /// Extract the editor state from the workflow
    pub fn into_editor_state(self) -> (LocalChainEditor, GraphUserState) {
        (self.graph_editor, self.user_state)
    }
}

/// Show a save file dialog and return the selected path
pub fn show_save_dialog() -> Option<std::path::PathBuf> {
    rfd::FileDialog::new()
        .add_filter("LocalChain Workflow", &[WORKFLOW_EXTENSION])
        .add_filter("JSON", &["json"])
        .set_title("Save Workflow")
        .save_file()
}

/// Show an open file dialog and return the selected path
pub fn show_open_dialog() -> Option<std::path::PathBuf> {
    rfd::FileDialog::new()
        .add_filter("LocalChain Workflow", &[WORKFLOW_EXTENSION])
        .add_filter("JSON", &["json"])
        .add_filter("All Files", &["*"])
        .set_title("Open Workflow")
        .pick_file()
}

/// Save a workflow to the specified path
pub fn save_workflow(
    graph_editor: &LocalChainEditor,
    user_state: &GraphUserState,
    path: impl AsRef<Path>,
) -> anyhow::Result<()> {
    let workflow = WorkflowFile::new(graph_editor, user_state);
    workflow.save_to_file(path)
}

/// Load a workflow from the specified path
pub fn load_workflow(
    path: impl AsRef<Path>,
) -> anyhow::Result<(LocalChainEditor, GraphUserState)> {
    let workflow = WorkflowFile::load_from_file(path)?;
    Ok(workflow.into_editor_state())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_workflow_version() {
        let editor = LocalChainEditor::default();
        let user_state = GraphUserState::default();
        let workflow = WorkflowFile::new(&editor, &user_state);
        
        assert_eq!(workflow.version, "1.0.0");
    }
}
