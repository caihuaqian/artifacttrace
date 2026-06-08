//! Memory import configuration.

use std::time::Duration;

const DEFAULT_IMPORT_BATCH_SIZE: usize = 10;
const DEFAULT_MAX_BATCH_COUNT: usize = 100;
const DEFAULT_TENCENTDB_BASE_URL: &str = "http://127.0.0.1:8420";
const DEFAULT_TENCENTDB_TIMEOUT_MS: u64 = 120_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryBackendMode {
    LocalRust,
    TencentDbSeed,
}

impl MemoryBackendMode {
    fn from_env_value(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "tencentdb-seed" | "tencentdb_seed" | "tencentdb" | "tdai-seed" => Self::TencentDbSeed,
            _ => Self::LocalRust,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MemoryImportConfig {
    pub backend: MemoryBackendMode,
    pub batch_size: usize,
    pub max_batch_count: usize,
    pub tencentdb: TencentDbConfig,
}

#[derive(Debug, Clone)]
pub struct TencentDbConfig {
    pub base_url: String,
    pub timeout: Duration,
}

impl MemoryImportConfig {
    pub fn from_env() -> Self {
        let backend = std::env::var("MEMORY_BACKEND")
            .map(|value| MemoryBackendMode::from_env_value(&value))
            .unwrap_or(MemoryBackendMode::LocalRust);

        Self {
            backend,
            batch_size: env_usize("MEMORY_IMPORT_BATCH_SIZE", DEFAULT_IMPORT_BATCH_SIZE),
            max_batch_count: env_usize("MEMORY_IMPORT_MAX_BATCH_COUNT", DEFAULT_MAX_BATCH_COUNT),
            tencentdb: TencentDbConfig::from_env(),
        }
    }
}

impl TencentDbConfig {
    pub fn from_env() -> Self {
        let base_url = std::env::var("TENCENTDB_MEMORY_BASE_URL")
            .unwrap_or_else(|_| DEFAULT_TENCENTDB_BASE_URL.to_string());
        let timeout_ms = env_u64("TENCENTDB_MEMORY_TIMEOUT_MS", DEFAULT_TENCENTDB_TIMEOUT_MS);

        Self {
            base_url,
            timeout: Duration::from_millis(timeout_ms),
        }
    }
}

fn env_usize(key: &str, default_value: usize) -> usize {
    std::env::var(key)
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(default_value)
}

fn env_u64(key: &str, default_value: u64) -> u64 {
    std::env::var(key)
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(default_value)
}
