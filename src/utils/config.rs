//! Configuration management

use serde::{Deserialize, Serialize};

/// Application configuration
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Config {
    /// LM Studio server port
    pub server_port: u16,

    /// Default GPU offload strategy
    pub default_gpu: GpuConfig,

    /// Default context length
    pub default_context_length: usize,

    /// Model loading timeout in milliseconds
    pub model_load_timeout_ms: u64,

    /// Poll interval for model readiness in milliseconds
    pub poll_interval_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum GpuConfig {
    Max,
    Off,
    Fraction(f32),
}

impl Default for Config {
    fn default() -> Self {
        Self {
            server_port: 1234,
            default_gpu: GpuConfig::Max,
            default_context_length: 4096,
            model_load_timeout_ms: 60000,
            poll_interval_ms: 500,
        }
    }
}

/// Retry configuration for transient failure handling
#[derive(Debug, Clone, Copy)]
pub struct RetryConfig {
    /// Maximum number of retry attempts
    pub max_retries: u32,
    /// Base delay between retries in milliseconds
    pub base_delay_ms: u64,
    /// Maximum delay between retries in milliseconds
    pub max_delay_ms: u64,
    /// Multiplier for exponential backoff
    pub backoff_multiplier: f64,
}

impl RetryConfig {
    /// Check if we should retry based on the current attempt count
    pub fn should_retry(&self, attempt: u32) -> bool {
        attempt < self.max_retries
    }

    /// Calculate the delay for a specific attempt using exponential backoff
    pub fn delay_for_attempt(&self, attempt: u32) -> std::time::Duration {
        let delay_ms = if attempt == 0 {
            self.base_delay_ms
        } else {
            let multiplier = self.backoff_multiplier.powi(attempt as i32);
            let delay = (self.base_delay_ms as f64 * multiplier) as u64;
            delay.min(self.max_delay_ms)
        };
        std::time::Duration::from_millis(delay_ms)
    }
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_retries: 3,
            base_delay_ms: 1000,
            max_delay_ms: 30000,
            backoff_multiplier: 2.0,
        }
    }
}

impl Config {
    /// Load configuration from file or return defaults
    pub fn load() -> Self {
        // Try to load from config file
        if let Ok(content) = std::fs::read_to_string("localchain.toml") {
            if let Ok(config) = toml::from_str(&content) {
                return config;
            }
        }

        // Fall back to defaults
        Self::default()
    }

    /// Save configuration to file
    pub fn save(&self) -> anyhow::Result<()> {
        let content = toml::to_string_pretty(self)?;
        std::fs::write("localchain.toml", content)?;
        Ok(())
    }

    /// Load configuration from a specific path
    pub fn load_from(path: &str) -> anyhow::Result<Self> {
        let content = std::fs::read_to_string(path)?;
        let config: Config = toml::from_str(&content)?;
        Ok(config)
    }

    /// Save configuration to a specific path
    pub fn save_to(&self, path: &str) -> anyhow::Result<()> {
        let content = toml::to_string_pretty(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    // ===== Default Tests =====

    #[test]
    fn test_default_config() {
        let config = Config::default();
        assert_eq!(config.server_port, 1234);
        assert_eq!(config.default_context_length, 4096);
        assert_eq!(config.model_load_timeout_ms, 60000);
        assert_eq!(config.poll_interval_ms, 500);
        assert!(matches!(config.default_gpu, GpuConfig::Max));
    }

    #[test]
    fn test_default_trait() {
        let config: Config = Default::default();
        assert_eq!(config.server_port, 1234);
    }

    // ===== Serialization Tests =====

    #[test]
    fn test_serialize_default_config() {
        let config = Config::default();
        let toml_str = toml::to_string_pretty(&config).unwrap();
        assert!(toml_str.contains("server_port"));
        assert!(toml_str.contains("1234"));
        assert!(toml_str.contains("default_gpu"));
        assert!(toml_str.contains("max"));
    }

    #[test]
    fn test_deserialize_config() {
        let toml_str = r#"
server_port = 5678
default_context_length = 8192
model_load_timeout_ms = 30000
poll_interval_ms = 1000

[default_gpu]
fraction = 0.5
"#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert_eq!(config.server_port, 5678);
        assert_eq!(config.default_context_length, 8192);
        assert_eq!(config.model_load_timeout_ms, 30000);
        assert_eq!(config.poll_interval_ms, 1000);
        assert_eq!(config.default_gpu, GpuConfig::Fraction(0.5));
    }

    // ===== GPU Config Tests =====

    #[test]
    fn test_gpu_config_max() {
        let config = Config {
            default_gpu: GpuConfig::Max,
            ..Default::default()
        };
        let toml_str = toml::to_string_pretty(&config).unwrap();
        assert!(toml_str.contains("max"));
    }

    #[test]
    fn test_gpu_config_off() {
        let config = Config {
            default_gpu: GpuConfig::Off,
            ..Default::default()
        };
        let toml_str = toml::to_string_pretty(&config).unwrap();
        assert!(toml_str.contains("off"));
    }

    #[test]
    fn test_gpu_config_fraction() {
        let config = Config {
            default_gpu: GpuConfig::Fraction(0.75),
            ..Default::default()
        };
        let toml_str = toml::to_string_pretty(&config).unwrap();
        assert!(toml_str.contains("fraction"));
        assert!(toml_str.contains("0.75"));
    }

    #[test]
    fn test_gpu_config_equality() {
        assert_eq!(GpuConfig::Max, GpuConfig::Max);
        assert_eq!(GpuConfig::Off, GpuConfig::Off);
        assert_eq!(GpuConfig::Fraction(0.5), GpuConfig::Fraction(0.5));
        assert_ne!(GpuConfig::Max, GpuConfig::Off);
        assert_ne!(GpuConfig::Fraction(0.5), GpuConfig::Fraction(0.75));
    }

    // ===== File I/O Tests =====

    #[test]
    fn test_save_and_load_config() {
        let temp_dir = tempfile::tempdir().unwrap();
        let config_path = temp_dir.path().join("test_config.toml");
        let config_path_str = config_path.to_str().unwrap();

        let original_config = Config {
            server_port: 9999,
            default_gpu: GpuConfig::Fraction(0.8),
            default_context_length: 2048,
            model_load_timeout_ms: 45000,
            poll_interval_ms: 750,
        };

        // Save the config
        original_config.save_to(config_path_str).unwrap();

        // Verify file exists and has content
        assert!(config_path.exists());
        let content = std::fs::read_to_string(&config_path).unwrap();
        assert!(content.contains("9999"));
        assert!(content.contains("0.8"));

        // Load the config
        let loaded_config = Config::load_from(config_path_str).unwrap();

        assert_eq!(original_config, loaded_config);
    }

    #[test]
    fn test_save_creates_valid_toml() {
        let temp_dir = tempfile::tempdir().unwrap();
        let config_path = temp_dir.path().join("config.toml");

        let config = Config::default();
        config.save_to(config_path.to_str().unwrap()).unwrap();

        // Verify it's valid TOML by parsing it
        let content = std::fs::read_to_string(&config_path).unwrap();
        let _: Config = toml::from_str(&content).unwrap();
    }

    // ===== Load Error Handling Tests =====

    #[test]
    fn test_load_from_nonexistent_file() {
        let result = Config::load_from("/nonexistent/path/config.toml");
        assert!(result.is_err());
    }

    #[test]
    fn test_load_from_invalid_toml() {
        let temp_dir = tempfile::tempdir().unwrap();
        let config_path = temp_dir.path().join("invalid.toml");

        // Write invalid TOML
        let mut file = std::fs::File::create(&config_path).unwrap();
        file.write_all(b"invalid toml content [[[").unwrap();
        drop(file);

        let result = Config::load_from(config_path.to_str().unwrap());
        assert!(result.is_err());
    }

    #[test]
    fn test_load_from_partial_config_fails() {
        let temp_dir = tempfile::tempdir().unwrap();
        let config_path = temp_dir.path().join("partial.toml");

        // Write partial config - missing required fields
        let mut file = std::fs::File::create(&config_path).unwrap();
        file.write_all(b"server_port = 1234\n").unwrap();
        drop(file);

        // Should fail because required fields are missing
        let result = Config::load_from(config_path.to_str().unwrap());
        assert!(result.is_err());
    }

    // ===== Config Equality Tests =====

    #[test]
    fn test_config_equality() {
        let config1 = Config::default();
        let config2 = Config::default();
        assert_eq!(config1, config2);

        let config3 = Config {
            server_port: 9999,
            ..Default::default()
        };
        assert_ne!(config1, config3);
    }

    #[test]
    fn test_config_clone() {
        let config = Config {
            server_port: 5678,
            default_gpu: GpuConfig::Off,
            ..Default::default()
        };
        let cloned = config.clone();
        assert_eq!(config, cloned);
    }

    // ===== Round-trip Tests =====

    #[test]
    fn test_config_roundtrip() {
        let configs = vec![
            Config::default(),
            Config {
                server_port: 1,
                default_gpu: GpuConfig::Off,
                default_context_length: 1,
                model_load_timeout_ms: 1,
                poll_interval_ms: 1,
            },
            Config {
                server_port: 65535,
                default_gpu: GpuConfig::Fraction(0.999),
                default_context_length: 999999,
                model_load_timeout_ms: 999999,
                poll_interval_ms: 999999,
            },
        ];

        let temp_dir = tempfile::tempdir().unwrap();

        for (i, original) in configs.iter().enumerate() {
            let path = temp_dir.path().join(format!("config_{}.toml", i));
            let path_str = path.to_str().unwrap();

            original.save_to(path_str).unwrap();
            let loaded = Config::load_from(path_str).unwrap();

            assert_eq!(*original, loaded);
        }
    }
}
