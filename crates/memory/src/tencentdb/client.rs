use reqwest::StatusCode;

use crate::config::TencentDbConfig;
use crate::import::MemoryImportError;

use super::types::{GatewayErrorResponse, SeedRequest, SeedResponse};

#[derive(Debug, Clone)]
pub struct TencentDbMemoryClient {
    base_url: String,
    client: reqwest::Client,
}

impl TencentDbMemoryClient {
    pub fn new(config: TencentDbConfig) -> Result<Self, MemoryImportError> {
        let client = reqwest::Client::builder()
            .timeout(config.timeout)
            .no_proxy()
            .build()
            .map_err(|err| MemoryImportError::TencentDbSeedFailed {
                message: format!("failed to build HTTP client: {}", err),
            })?;

        Ok(Self {
            base_url: config.base_url.trim_end_matches('/').to_string(),
            client,
        })
    }

    pub async fn seed(&self, request: &SeedRequest) -> Result<SeedResponse, MemoryImportError> {
        let url = format!("{}/seed", self.base_url);
        let response = self
            .client
            .post(&url)
            .json(request)
            .send()
            .await
            .map_err(|err| MemoryImportError::TencentDbSeedFailed {
                message: format!("failed to call {}: {}", url, err),
            })?;

        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|err| MemoryImportError::TencentDbSeedFailed {
                message: format!("failed to read {} response body: {}", url, err),
            })?;

        if !status.is_success() {
            return Err(MemoryImportError::TencentDbSeedFailed {
                message: format_seed_error(status, &body),
            });
        }

        serde_json::from_str::<SeedResponse>(&body).map_err(|err| {
            MemoryImportError::TencentDbSeedFailed {
                message: format!("failed to parse {} response: {}; body={}", url, err, body),
            }
        })
    }
}

fn format_seed_error(status: StatusCode, body: &str) -> String {
    if let Ok(error) = serde_json::from_str::<GatewayErrorResponse>(body) {
        if let Some(code) = error.code {
            return format!(
                "TencentDB /seed returned HTTP {}: {} ({})",
                status, error.error, code
            );
        }
        return format!("TencentDB /seed returned HTTP {}: {}", status, error.error);
    }

    format!("TencentDB /seed returned HTTP {}: {}", status, body)
}
