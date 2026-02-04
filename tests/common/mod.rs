//! Common test utilities for LocalChain integration tests

pub mod mock_cli;
pub mod mock_server;
pub mod test_executor;

use std::sync::Once;

static INIT: Once = Once::new();

/// Initialize tracing for tests
pub fn init_test_tracing() {
    INIT.call_once(|| {
        let _ = tracing_subscriber::fmt()
            .with_env_filter("localchain=debug,wiremock=debug")
            .with_test_writer()
            .try_init();
    });
}

/// Generate a unique test identifier
pub fn test_id() -> String {
    format!("test_{}", uuid::Uuid::new_v4().to_string().split('-').next().unwrap())
}

/// Default test model path
pub const TEST_MODEL_PATH: &str = "test-model-q4.gguf";

/// Default test model identifier
pub const TEST_MODEL_ID: &str = "active_worker_node";
