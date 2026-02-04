//! LM Studio server management

use anyhow::{Context, Result};
use std::net::TcpListener;

/// Default LM Studio server port
pub const DEFAULT_PORT: u16 = 1234;

/// Check if a port is available
pub fn is_port_available(port: u16) -> bool {
    TcpListener::bind(format!("127.0.0.1:{}", port)).is_ok()
}

/// Get the base URL for the LM Studio API
pub fn api_base_url(port: u16) -> String {
    format!("http://localhost:{}/v1", port)
}

/// Server status information
#[derive(Debug, Clone)]
pub struct ServerStatus {
    pub running: bool,
    pub port: u16,
    pub models_loaded: usize,
}

/// Check LM Studio server status
pub async fn check_server_status(port: u16) -> Result<ServerStatus> {
    let url = format!("http://localhost:{}/v1/models", port);

    let client = reqwest::Client::new();
    let response = client
        .get(&url)
        .timeout(std::time::Duration::from_secs(5))
        .send()
        .await;

    match response {
        Ok(resp) if resp.status().is_success() => {
            let body: serde_json::Value = resp.json().await
                .context("Failed to parse models response")?;

            let models_loaded = body
                .get("data")
                .and_then(|d| d.as_array())
                .map(|a| a.len())
                .unwrap_or(0);

            Ok(ServerStatus {
                running: true,
                port,
                models_loaded,
            })
        }
        Ok(_) => Ok(ServerStatus {
            running: true,
            port,
            models_loaded: 0,
        }),
        Err(_) => Ok(ServerStatus {
            running: false,
            port,
            models_loaded: 0,
        }),
    }
}
