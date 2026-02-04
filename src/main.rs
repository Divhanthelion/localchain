//! LocalChain - Sequential LLM Orchestration
//!
//! A Rust GUI application for chaining local LLM models using LM Studio.

use eframe::egui;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

mod gui;
mod infrastructure;
mod cognitive;
mod modulation;
mod orchestration;
mod utils;

fn main() -> eframe::Result<()> {
    // Initialize logging
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer())
        .with(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    tracing::info!("Starting LocalChain");

    // Cleanup any zombie models from previous sessions
    if let Err(e) = infrastructure::cleanup_on_startup() {
        tracing::warn!("Startup cleanup failed: {}", e);
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([800.0, 600.0]),
        ..Default::default()
    };

    eframe::run_native(
        "LocalChain - Sequential Model Orchestrator",
        options,
        Box::new(|cc| Ok(Box::new(gui::App::new(cc)))),
    )
}
