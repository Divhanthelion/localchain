//! Tests for the mock CLI implementation
//!
//! These tests verify the MockLmsCli behaves correctly.

mod common;

use common::{
    mock_cli::{MockLmsCli, LmsCli, LoadConfig, GpuOffload},
    init_test_tracing,
};

#[tokio::test]
async fn test_mock_load_and_list() {
    init_test_tracing();

    let mock = MockLmsCli::new();
    
    // Initially no models loaded
    let loaded = mock.list_loaded().await.unwrap();
    assert!(loaded.is_empty());

    // Load a model
    let config = LoadConfig {
        model_path: "test-model.gguf".to_string(),
        identifier: "test-model-1".to_string(),
        gpu: GpuOffload::Max,
        context_length: Some(4096),
        ttl: None,
    };

    mock.load_model(config).await.unwrap();

    // Should be in loaded list
    let loaded = mock.list_loaded().await.unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].identifier, "test-model-1");
    assert_eq!(loaded[0].path, "test-model.gguf");
}

#[tokio::test]
async fn test_mock_unload() {
    init_test_tracing();

    let mock = MockLmsCli::new();

    // Load two models
    mock.load_model(LoadConfig {
        model_path: "model1.gguf".to_string(),
        identifier: "model-1".to_string(),
        gpu: GpuOffload::Max,
        context_length: None,
        ttl: None,
    }).await.unwrap();

    mock.load_model(LoadConfig {
        model_path: "model2.gguf".to_string(),
        identifier: "model-2".to_string(),
        gpu: GpuOffload::Off,
        context_length: Some(2048),
        ttl: Some(3600),
    }).await.unwrap();

    assert_eq!(mock.loaded_model_count().await, 2);

    // Unload one
    mock.unload_model("model-1").await.unwrap();
    
    assert_eq!(mock.loaded_model_count().await, 1);
    assert!(!mock.is_model_loaded("model-1").await);
    assert!(mock.is_model_loaded("model-2").await);
}

#[tokio::test]
async fn test_mock_unload_all() {
    init_test_tracing();

    let mock = MockLmsCli::new();

    // Load multiple models
    for i in 0..3 {
        mock.load_model(LoadConfig {
            model_path: format!("model{}.gguf", i),
            identifier: format!("model-{}", i),
            gpu: GpuOffload::Max,
            context_length: None,
            ttl: None,
        }).await.unwrap();
    }

    assert_eq!(mock.loaded_model_count().await, 3);

    // Unload all
    mock.unload_all().await.unwrap();

    assert_eq!(mock.loaded_model_count().await, 0);
}

#[tokio::test]
async fn test_mock_wait_for_model_ready() {
    init_test_tracing();

    let mock = MockLmsCli::new();
    let mock_clone = mock.clone();

    // Start loading in background with delay
    mock_clone.set_load_delay(100).await;
    
    let load_handle = tokio::spawn(async move {
        mock_clone.load_model(LoadConfig {
            model_path: "slow-model.gguf".to_string(),
            identifier: "slow-model".to_string(),
            gpu: GpuOffload::Max,
            context_length: None,
            ttl: None,
        }).await.unwrap();
    });

    // Try to wait for it (should eventually succeed)
    let wait_result = mock.wait_for_model_ready("slow-model", 5000).await;
    assert!(wait_result.is_ok());

    load_handle.await.unwrap();
}

#[tokio::test]
async fn test_mock_wait_for_model_timeout() {
    init_test_tracing();

    let mock = MockLmsCli::new();

    // Don't actually load the model
    let wait_result = mock.wait_for_model_ready("never-loaded", 100).await;
    
    assert!(wait_result.is_err());
    assert!(wait_result.unwrap_err().to_string().contains("Timeout"));
}

#[tokio::test]
async fn test_mock_simulate_model_loaded() {
    init_test_tracing();

    let mock = MockLmsCli::new();

    // Simulate model being loaded externally
    mock.simulate_model_loaded("external-model", "/path/to/model.gguf").await;

    assert!(mock.is_model_loaded("external-model").await);
    
    let loaded = mock.list_loaded().await.unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].identifier, "external-model");
}

#[tokio::test]
async fn test_mock_available_models() {
    init_test_tracing();

    let mock = MockLmsCli::new();

    mock.add_available_model("model1.gguf", Some(1_000_000)).await;
    mock.add_available_model("model2.gguf", Some(2_000_000)).await;
    mock.add_available_model("model3.gguf", None).await;

    let available = mock.list_available().await.unwrap();
    assert_eq!(available.len(), 3);
    assert_eq!(available[0].path, "model1.gguf");
    assert_eq!(available[0].size, Some(1_000_000));
}

#[tokio::test]
async fn test_mock_load_failure() {
    init_test_tracing();

    let mock = MockLmsCli::new();
    mock.fail_load_with("Out of VRAM").await;

    let result = mock.load_model(LoadConfig {
        model_path: "huge-model.gguf".to_string(),
        identifier: "huge-model".to_string(),
        gpu: GpuOffload::Max,
        context_length: None,
        ttl: None,
    }).await;

    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("Out of VRAM"));
}

#[tokio::test]
async fn test_mock_unload_failure() {
    init_test_tracing();

    let mock = MockLmsCli::new();

    // First load a model successfully
    mock.load_model(LoadConfig {
        model_path: "model.gguf".to_string(),
        identifier: "test-model".to_string(),
        gpu: GpuOffload::Max,
        context_length: None,
        ttl: None,
    }).await.unwrap();

    // Then make unload fail
    mock.fail_unload_with("Permission denied").await;

    let result = mock.unload_model("test-model").await;
    
    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("Permission denied"));
}

#[tokio::test]
async fn test_mock_clear_failures() {
    init_test_tracing();

    let mock = MockLmsCli::new();

    // Set failure
    mock.fail_load_with("Error").await;

    let result1 = mock.load_model(LoadConfig {
        model_path: "model.gguf".to_string(),
        identifier: "model".to_string(),
        gpu: GpuOffload::Max,
        context_length: None,
        ttl: None,
    }).await;
    assert!(result1.is_err());

    // Clear failures
    mock.clear_failures().await;

    // Should succeed now
    let result2 = mock.load_model(LoadConfig {
        model_path: "model.gguf".to_string(),
        identifier: "model".to_string(),
        gpu: GpuOffload::Max,
        context_length: None,
        ttl: None,
    }).await;
    assert!(result2.is_ok());
}

#[tokio::test]
async fn test_mock_gpu_offload_variants() {
    init_test_tracing();

    let mock = MockLmsCli::new();

    // Test Max
    mock.load_model(LoadConfig {
        model_path: "model1.gguf".to_string(),
        identifier: "model-max".to_string(),
        gpu: GpuOffload::Max,
        context_length: None,
        ttl: None,
    }).await.unwrap();

    // Test Off
    mock.load_model(LoadConfig {
        model_path: "model2.gguf".to_string(),
        identifier: "model-off".to_string(),
        gpu: GpuOffload::Off,
        context_length: None,
        ttl: None,
    }).await.unwrap();

    // Test Fraction
    mock.load_model(LoadConfig {
        model_path: "model3.gguf".to_string(),
        identifier: "model-frac".to_string(),
        gpu: GpuOffload::Fraction(0.5),
        context_length: None,
        ttl: None,
    }).await.unwrap();

    assert_eq!(mock.loaded_model_count().await, 3);
}

#[tokio::test]
async fn test_mock_load_delay() {
    init_test_tracing();

    let mock = MockLmsCli::new();
    mock.set_load_delay(200).await;

    let start = std::time::Instant::now();

    mock.load_model(LoadConfig {
        model_path: "slow-model.gguf".to_string(),
        identifier: "slow".to_string(),
        gpu: GpuOffload::Max,
        context_length: None,
        ttl: None,
    }).await.unwrap();

    let elapsed = start.elapsed();
    
    // Should take at least the delay time
    assert!(elapsed >= std::time::Duration::from_millis(200));
}

#[tokio::test]
async fn test_mock_concurrent_loads() {
    init_test_tracing();

    let mock = MockLmsCli::new();

    // Try to load multiple models concurrently
    let handles: Vec<_> = (0..5)
        .map(|i| {
            let mock_clone = mock.clone();
            tokio::spawn(async move {
                mock_clone.load_model(LoadConfig {
                    model_path: format!("model{}.gguf", i),
                    identifier: format!("model-{}", i),
                    gpu: GpuOffload::Max,
                    context_length: None,
                    ttl: None,
                }).await
            })
        })
        .collect();

    // Wait for all to complete
    for handle in handles {
        handle.await.unwrap().unwrap();
    }

    assert_eq!(mock.loaded_model_count().await, 5);
}
