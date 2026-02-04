//! LM Studio CLI command wrappers

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use tokio::process::Command;
use std::process::Stdio;

/// Represents a loaded model from `lms ps --json`
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadedModel {
    pub identifier: String,
    pub path: String,
    #[serde(default)]
    pub state: String,
}

/// Represents an available model from `lms ls --json`
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AvailableModel {
    pub path: String,
    #[serde(default)]
    pub size: Option<u64>,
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

impl GpuOffload {
    fn as_arg(&self) -> String {
        match self {
            GpuOffload::Max => "max".to_string(),
            GpuOffload::Off => "off".to_string(),
            GpuOffload::Fraction(f) => format!("{:.2}", f),
        }
    }
}

/// Load a model into LM Studio
pub async fn load_model(config: LoadConfig) -> Result<()> {
    tracing::info!("Loading model: {} as {}", config.model_path, config.identifier);

    let mut cmd = Command::new("lms");
    cmd.arg("load")
        .arg(&config.model_path)
        .arg("--identifier")
        .arg(&config.identifier)
        .arg("--gpu")
        .arg(config.gpu.as_arg());

    if let Some(ctx_len) = config.context_length {
        cmd.arg("--context-length").arg(ctx_len.to_string());
    }

    if let Some(ttl) = config.ttl {
        cmd.arg("--ttl").arg(ttl.to_string());
    }

    let output = cmd
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .context("Failed to spawn lms load")?
        .wait_with_output()
        .await
        .context("Failed to wait for lms load")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("lms load failed: {}", stderr);
    }

    Ok(())
}

/// Unload a specific model by identifier
pub async fn unload_model(identifier: &str) -> Result<()> {
    tracing::info!("Unloading model: {}", identifier);

    let output = Command::new("lms")
        .arg("unload")
        .arg(identifier)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .context("Failed to spawn lms unload")?
        .wait_with_output()
        .await
        .context("Failed to wait for lms unload")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("lms unload failed: {}", stderr);
    }

    Ok(())
}

/// Unload all loaded models
pub async fn unload_all() -> Result<()> {
    tracing::info!("Unloading all models");

    let output = Command::new("lms")
        .arg("unload")
        .arg("--all")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .context("Failed to spawn lms unload --all")?
        .wait_with_output()
        .await
        .context("Failed to wait for lms unload --all")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        tracing::warn!("lms unload --all returned non-zero: {}", stderr);
    }

    Ok(())
}

/// List currently loaded models
pub async fn list_loaded() -> Result<Vec<LoadedModel>> {
    let output = Command::new("lms")
        .arg("ps")
        .arg("--json")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .context("Failed to spawn lms ps")?
        .wait_with_output()
        .await
        .context("Failed to wait for lms ps")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("lms ps failed: {}", stderr);
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let models: Vec<LoadedModel> = serde_json::from_str(&stdout)
        .context("Failed to parse lms ps JSON output")?;

    Ok(models)
}

/// List available models on disk
pub async fn list_available() -> Result<Vec<AvailableModel>> {
    let output = Command::new("lms")
        .arg("ls")
        .arg("--json")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .context("Failed to spawn lms ls")?
        .wait_with_output()
        .await
        .context("Failed to wait for lms ls")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("lms ls failed: {}", stderr);
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let models: Vec<AvailableModel> = serde_json::from_str(&stdout)
        .context("Failed to parse lms ls JSON output")?;

    Ok(models)
}

/// Poll until a model with the given identifier is loaded
pub async fn wait_for_model_ready(identifier: &str, timeout_ms: u64) -> Result<()> {
    let start = std::time::Instant::now();
    let timeout = std::time::Duration::from_millis(timeout_ms);
    let poll_interval = std::time::Duration::from_millis(500);

    loop {
        if start.elapsed() > timeout {
            anyhow::bail!("Timeout waiting for model {} to be ready", identifier);
        }

        match list_loaded().await {
            Ok(models) => {
                if models.iter().any(|m| m.identifier == identifier) {
                    tracing::info!("Model {} is ready", identifier);
                    return Ok(());
                }
            }
            Err(e) => {
                tracing::warn!("Error checking model status: {}", e);
            }
        }

        tokio::time::sleep(poll_interval).await;
    }
}
