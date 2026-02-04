//! Infrastructure layer - LM Studio CLI integration

pub mod lms_cli;
pub mod server;

pub use lms_cli::*;
pub use server::*;

use anyhow::Result;

/// Cleanup any zombie models from previous sessions
pub fn cleanup_on_startup() -> Result<()> {
    tracing::info!("Running startup cleanup: lms unload --all");

    let output = std::process::Command::new("lms")
        .arg("unload")
        .arg("--all")
        .output()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        tracing::warn!("Cleanup command returned non-zero: {}", stderr);
    }

    Ok(())
}
