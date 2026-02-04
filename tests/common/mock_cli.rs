//! Mock implementations for LM Studio CLI commands
//! 
//! This module provides a trait-based abstraction for CLI operations,
//! allowing tests to mock the `lms` command behavior without actually
//! executing external commands.

use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

/// Represents the state of a mock loaded model
#[derive(Debug, Clone)]
pub struct MockModelState {
    pub identifier: String,
    pub path: String,
    pub state: String,
    pub loaded_at: std::time::Instant,
}

/// Trait for CLI operations abstraction
#[async_trait::async_trait]
pub trait LmsCli: Send + Sync {
    /// Load a model
    async fn load_model(&self, config: LoadConfig) -> anyhow::Result<()>;
    
    /// Unload a specific model
    async fn unload_model(&self, identifier: &str) -> anyhow::Result<()>;
    
    /// Unload all models
    async fn unload_all(&self) -> anyhow::Result<()>;
    
    /// List loaded models
    async fn list_loaded(&self) -> anyhow::Result<Vec<LoadedModelInfo>>;
    
    /// List available models
    async fn list_available(&self) -> anyhow::Result<Vec<AvailableModelInfo>>;
    
    /// Wait for a model to be ready
    async fn wait_for_model_ready(&self, identifier: &str, timeout_ms: u64) -> anyhow::Result<()>;
}

/// Configuration for loading a model
#[derive(Debug, Clone)]
pub struct LoadConfig {
    pub model_path: String,
    pub identifier: String,
    pub gpu: GpuOffload,
    pub context_length: Option<usize>,
    pub ttl: Option<u64>,
}

/// GPU offload strategy
#[derive(Debug, Clone, Default)]
pub enum GpuOffload {
    #[default]
    Max,
    Off,
    Fraction(f32),
}

/// Info about a loaded model
#[derive(Debug, Clone)]
pub struct LoadedModelInfo {
    pub identifier: String,
    pub path: String,
    pub state: String,
}

/// Info about an available model
#[derive(Debug, Clone)]
pub struct AvailableModelInfo {
    pub path: String,
    pub size: Option<u64>,
}

/// Mock implementation of the LMS CLI
#[derive(Debug, Clone)]
pub struct MockLmsCli {
    state: Arc<RwLock<MockCliState>>,
}

#[derive(Debug, Default)]
struct MockCliState {
    loaded_models: HashMap<String, MockModelState>,
    available_models: Vec<AvailableModelInfo>,
    load_delay_ms: u64,
    should_fail_load: Option<String>,
    should_fail_unload: Option<String>,
}

impl MockLmsCli {
    /// Create a new mock CLI with default state
    pub fn new() -> Self {
        Self {
            state: Arc::new(RwLock::new(MockCliState::default())),
        }
    }

    /// Add an available model to the mock
    pub async fn add_available_model(&self, path: &str, size: Option<u64>) {
        let mut state = self.state.write().await;
        state.available_models.push(AvailableModelInfo {
            path: path.to_string(),
            size,
        });
    }

    /// Set a simulated delay for load operations
    pub async fn set_load_delay(&self, delay_ms: u64) {
        let mut state = self.state.write().await;
        state.load_delay_ms = delay_ms;
    }

    /// Configure the mock to fail load operations with a specific error
    pub async fn fail_load_with(&self, error: &str) {
        let mut state = self.state.write().await;
        state.should_fail_load = Some(error.to_string());
    }

    /// Configure the mock to fail unload operations with a specific error
    pub async fn fail_unload_with(&self, error: &str) {
        let mut state = self.state.write().await;
        state.should_fail_unload = Some(error.to_string());
    }

    /// Clear all failure configurations
    pub async fn clear_failures(&self) {
        let mut state = self.state.write().await;
        state.should_fail_load = None;
        state.should_fail_unload = None;
    }

    /// Get the number of currently loaded models
    pub async fn loaded_model_count(&self) -> usize {
        let state = self.state.read().await;
        state.loaded_models.len()
    }

    /// Check if a specific model is loaded
    pub async fn is_model_loaded(&self, identifier: &str) -> bool {
        let state = self.state.read().await;
        state.loaded_models.contains_key(identifier)
    }

    /// Simulate a model being loaded externally (e.g., for testing wait_for_model_ready)
    pub async fn simulate_model_loaded(&self, identifier: &str, path: &str) {
        let mut state = self.state.write().await;
        state.loaded_models.insert(
            identifier.to_string(),
            MockModelState {
                identifier: identifier.to_string(),
                path: path.to_string(),
                state: "ready".to_string(),
                loaded_at: std::time::Instant::now(),
            },
        );
    }
}

#[async_trait::async_trait]
impl LmsCli for MockLmsCli {
    async fn load_model(&self, config: LoadConfig) -> anyhow::Result<()> {
        let mut state = self.state.write().await;

        // Check if we should simulate a failure
        if let Some(ref error) = state.should_fail_load {
            anyhow::bail!("lms load failed: {}", error);
        }

        // Simulate load delay
        let delay = state.load_delay_ms;
        drop(state);
        if delay > 0 {
            tokio::time::sleep(tokio::time::Duration::from_millis(delay)).await;
        }

        // Add the model to loaded models
        let mut state = self.state.write().await;
        state.loaded_models.insert(
            config.identifier.clone(),
            MockModelState {
                identifier: config.identifier,
                path: config.model_path,
                state: "ready".to_string(),
                loaded_at: std::time::Instant::now(),
            },
        );

        Ok(())
    }

    async fn unload_model(&self, identifier: &str) -> anyhow::Result<()> {
        let mut state = self.state.write().await;

        // Check if we should simulate a failure
        if let Some(ref error) = state.should_fail_unload {
            anyhow::bail!("lms unload failed: {}", error);
        }

        state.loaded_models.remove(identifier);
        Ok(())
    }

    async fn unload_all(&self) -> anyhow::Result<()> {
        let mut state = self.state.write().await;
        state.loaded_models.clear();
        Ok(())
    }

    async fn list_loaded(&self) -> anyhow::Result<Vec<LoadedModelInfo>> {
        let state = self.state.read().await;
        Ok(state
            .loaded_models
            .values()
            .map(|m| LoadedModelInfo {
                identifier: m.identifier.clone(),
                path: m.path.clone(),
                state: m.state.clone(),
            })
            .collect())
    }

    async fn list_available(&self) -> anyhow::Result<Vec<AvailableModelInfo>> {
        let state = self.state.read().await;
        Ok(state.available_models.clone())
    }

    async fn wait_for_model_ready(&self, identifier: &str, timeout_ms: u64) -> anyhow::Result<()> {
        let start = std::time::Instant::now();
        let timeout = std::time::Duration::from_millis(timeout_ms);
        let poll_interval = std::time::Duration::from_millis(50);

        loop {
            if start.elapsed() > timeout {
                anyhow::bail!("Timeout waiting for model {} to be ready", identifier);
            }

            let state = self.state.read().await;
            if state.loaded_models.contains_key(identifier) {
                return Ok(());
            }
            drop(state);

            tokio::time::sleep(poll_interval).await;
        }
    }
}

impl Default for MockLmsCli {
    fn default() -> Self {
        Self::new()
    }
}

/// A "real" implementation that wraps the actual lms CLI commands
/// This is used in production and can be used in integration tests
/// that actually have LM Studio installed.
pub struct RealLmsCli;

impl RealLmsCli {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait::async_trait]
impl LmsCli for RealLmsCli {
    async fn load_model(&self, _config: LoadConfig) -> anyhow::Result<()> {
        // Delegate to actual lms_cli implementation
        todo!("Delegate to real implementation when needed")
    }

    async fn unload_model(&self, _identifier: &str) -> anyhow::Result<()> {
        todo!("Delegate to real implementation when needed")
    }

    async fn unload_all(&self) -> anyhow::Result<()> {
        todo!("Delegate to real implementation when needed")
    }

    async fn list_loaded(&self) -> anyhow::Result<Vec<LoadedModelInfo>> {
        todo!("Delegate to real implementation when needed")
    }

    async fn list_available(&self) -> anyhow::Result<Vec<AvailableModelInfo>> {
        todo!("Delegate to real implementation when needed")
    }

    async fn wait_for_model_ready(&self, _identifier: &str, _timeout_ms: u64) -> anyhow::Result<()> {
        todo!("Delegate to real implementation when needed")
    }
}

impl Default for RealLmsCli {
    fn default() -> Self {
        Self::new()
    }
}
