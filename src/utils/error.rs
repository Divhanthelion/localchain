//! Error types for LocalChain

use thiserror::Error;

/// Top-level error type for LocalChain
#[derive(Error, Debug)]
pub enum LocalChainError {
    #[error("Infrastructure error: {0}")]
    Infrastructure(#[from] InfrastructureError),

    #[error("Cognitive error: {0}")]
    Cognitive(#[from] CognitiveError),

    #[error("Modulation error: {0}")]
    Modulation(#[from] ModulationError),

    #[error("Orchestration error: {0}")]
    Orchestration(#[from] OrchestrationError),
}

/// Errors from the infrastructure layer
#[derive(Error, Debug)]
pub enum InfrastructureError {
    #[error("Failed to load model '{model}': {reason}")]
    ModelLoadFailed { model: String, reason: String },

    #[error("Failed to unload model '{model}': {reason}")]
    ModelUnloadFailed { model: String, reason: String },

    #[error("Model not ready after {timeout_ms}ms: {model}")]
    ModelTimeout { model: String, timeout_ms: u64 },

    #[error("LM Studio server not running on port {port}")]
    ServerNotRunning { port: u16 },

    #[error("CLI command failed: {0}")]
    CliError(String),
}

/// Errors from the cognitive layer
#[derive(Error, Debug)]
pub enum CognitiveError {
    #[error("API request failed: {0}")]
    RequestFailed(String),

    #[error("API returned error ({status}): {message}")]
    ApiError { status: u16, message: String },

    #[error("Failed to parse response: {0}")]
    ParseError(String),

    #[error("Connection refused - is LM Studio running?")]
    ConnectionRefused,

    #[error("Request timed out")]
    Timeout,
}

/// Errors from the modulation layer
#[derive(Error, Debug)]
pub enum ModulationError {
    #[error("Template syntax error: {0}")]
    TemplateSyntax(String),

    #[error("Template render failed: {0}")]
    RenderFailed(String),

    #[error("JSON extraction failed: no valid JSON found")]
    JsonExtractionFailed,

    #[error("Schema validation failed: {0}")]
    SchemaValidation(String),
}

/// Errors from the orchestration layer
#[derive(Error, Debug)]
pub enum OrchestrationError {
    #[error("Node not found: {0}")]
    NodeNotFound(String),

    #[error("Missing input for node: {0}")]
    MissingInput(String),

    #[error("Cycle detected in graph")]
    CycleDetected,

    #[error("Execution aborted by user")]
    Aborted,

    #[error("Chain execution failed at node {node}: {reason}")]
    ExecutionFailed { node: String, reason: String },
}
