use reqwest::{Response, StatusCode};
use serde::{de::DeserializeOwned, Serialize};

use crate::config::TencentDbConfig;
use crate::import::MemoryImportError;

use super::types::{
    GatewayErrorResponse, ListMarkdownFilesPayload, MarkdownFileDetail, SeedRequest, SeedResponse,
    TencentApiResponse, UpdateMarkdownFileRequest,
};

#[derive(Debug, thiserror::Error)]
pub enum TencentDbClientError {
    #[error("failed to call TencentDB memory endpoint {endpoint}: {message}")]
    Request { endpoint: String, message: String },

    #[error("TencentDB memory endpoint {endpoint} returned HTTP {status}: {message}")]
    Response {
        endpoint: String,
        status: u16,
        code: Option<String>,
        message: String,
    },

    #[error("failed to parse TencentDB memory endpoint {endpoint} response: {message}")]
    Parse { endpoint: String, message: String },
}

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

    pub async fn list_markdown_files(
        &self,
        view: &str,
    ) -> Result<ListMarkdownFilesPayload, TencentDbClientError> {
        let endpoint = format!("/api/memory/markdown-files?view={}", view);
        let url = format!("{}{}", self.base_url, endpoint);
        self.get_api_payload(&url, &endpoint).await
    }

    pub async fn get_markdown_file(
        &self,
        file_id: &str,
    ) -> Result<MarkdownFileDetail, TencentDbClientError> {
        let endpoint = format!("/api/memory/markdown-files/{}", file_id);
        let url = format!("{}{}", self.base_url, endpoint);
        self.get_api_payload(&url, &endpoint).await
    }

    pub async fn update_markdown_file(
        &self,
        file_id: &str,
        request: &UpdateMarkdownFileRequest,
    ) -> Result<MarkdownFileDetail, TencentDbClientError> {
        let endpoint = format!("/api/memory/markdown-files/{}", file_id);
        let url = format!("{}{}", self.base_url, endpoint);
        self.patch_api_payload(&url, &endpoint, request).await
    }

    async fn get_api_payload<T: DeserializeOwned>(
        &self,
        url: &str,
        endpoint: &str,
    ) -> Result<T, TencentDbClientError> {
        let response =
            self.client
                .get(url)
                .send()
                .await
                .map_err(|err| TencentDbClientError::Request {
                    endpoint: endpoint.to_string(),
                    message: err.to_string(),
                })?;

        read_api_payload(response, endpoint).await
    }

    async fn patch_api_payload<T, B>(
        &self,
        url: &str,
        endpoint: &str,
        body: &B,
    ) -> Result<T, TencentDbClientError>
    where
        T: DeserializeOwned,
        B: Serialize + ?Sized,
    {
        let response = self
            .client
            .patch(url)
            .json(body)
            .send()
            .await
            .map_err(|err| TencentDbClientError::Request {
                endpoint: endpoint.to_string(),
                message: err.to_string(),
            })?;

        read_api_payload(response, endpoint).await
    }
}

async fn read_api_payload<T: DeserializeOwned>(
    response: Response,
    endpoint: &str,
) -> Result<T, TencentDbClientError> {
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|err| TencentDbClientError::Request {
            endpoint: endpoint.to_string(),
            message: format!("failed to read response body: {}", err),
        })?;

    let parsed = serde_json::from_str::<TencentApiResponse<T>>(&body).map_err(|err| {
        TencentDbClientError::Parse {
            endpoint: endpoint.to_string(),
            message: format!("{}; body={}", err, body),
        }
    })?;

    if !status.is_success() || !parsed.success {
        let (code, message) = parsed
            .error
            .map(|err| (Some(err.code), err.message))
            .unwrap_or_else(|| (None, body));
        return Err(TencentDbClientError::Response {
            endpoint: endpoint.to_string(),
            status: status.as_u16(),
            code,
            message,
        });
    }

    parsed.payload.ok_or_else(|| TencentDbClientError::Parse {
        endpoint: endpoint.to_string(),
        message: "missing payload in successful response".to_string(),
    })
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
