//! OPL 知识库 API 客户端
//!
//! 封装 lds.opl.chat 知识库 API 调用

use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use artifacttrace_workspace::blob_store::BlobStore;

/// 知识库 API Base URL
const KNOWLEDGE_API_BASE: &str = "https://lds.opl.chat/api/v1";

/// 知识库信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Knowledge {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub file_count: Option<u32>,
    #[serde(default)]
    pub created_at: Option<i64>,  // Unix timestamp
}

/// 知识库列表响应
#[derive(Debug, Serialize, Deserialize)]
pub struct KnowledgeListResponse {
    #[serde(default)]
    pub items: Vec<Knowledge>,
    #[serde(default)]
    pub total: Option<u32>,
    #[serde(default)]
    pub page: Option<u32>,
}

/// 上传文件响应
#[derive(Debug, Serialize, Deserialize)]
pub struct FileUploadResponse {
    pub id: String,
    pub filename: String,
    #[serde(default)]
    pub size: Option<u64>,
}

/// OPL 知识库客户端
#[derive(Clone)]
pub struct OplKnowledgeClient {
    client: Client,
    web_token: String,
}

impl OplKnowledgeClient {
    /// 创建客户端，从 auth 文件读取 web_token
    pub fn from_auth_file(workspace_root: &PathBuf) -> Result<Self, String> {
        let auth_file = workspace_root.join(".at").join("opl.chat.auth.json");

        if !auth_file.exists() {
            return Err("Auth file not found. Please login first.".to_string());
        }

        let content = std::fs::read_to_string(&auth_file)
            .map_err(|e| format!("Failed to read auth file: {}", e))?;

        let auth: serde_json::Value = serde_json::from_str(&content)
            .map_err(|e| format!("Failed to parse auth file: {}", e))?;

        let web_token = auth["web_token"].as_str()
            .filter(|t| !t.is_empty())
            .ok_or("web_token not found in auth file. Please refresh web_token first.")?;

        Ok(Self {
            client: Client::new(),
            web_token: web_token.to_string(),
        })
    }

    /// 使用已有的 web_token 创建客户端
    pub fn with_token(web_token: String) -> Self {
        Self {
            client: Client::new(),
            web_token,
        }
    }

    /// 列出知识库
    pub async fn list_knowledge(&self) -> Result<Vec<Knowledge>, String> {
        let url = format!("{}/knowledge/search?page=1", KNOWLEDGE_API_BASE);

        tracing::info!("Listing knowledge bases: {}", url);

        let response = self.client
            .get(&url)
            .header("Authorization", format!("Bearer {}", self.web_token))
            .header("Content-Type", "application/json")
            .timeout(std::time::Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| format!("Request failed: {}", e))?;

        let status = response.status();
        tracing::info!("Knowledge list response status: {}", status);

        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(format!("API error ({}): {}", status, body));
        }

        let result: KnowledgeListResponse = response
            .json()
            .await
            .map_err(|e| format!("Failed to parse response: {}", e))?;

        tracing::info!("Found {} knowledge bases", result.items.len());
        Ok(result.items)
    }

    /// 创建知识库
    pub async fn create_knowledge(&self, name: &str) -> Result<Knowledge, String> {
        let url = format!("{}/knowledge/create", KNOWLEDGE_API_BASE);

        tracing::info!("Creating knowledge base: {} - {}", url, name);

        let body = serde_json::json!({
            "name": name,
            "description": format!("ArtifactTrace auto-synced artifacts for {}", name)
        });

        let response = self.client
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.web_token))
            .header("Content-Type", "application/json")
            .timeout(std::time::Duration::from_secs(30))
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Request failed: {}", e))?;

        let status = response.status();
        tracing::info!("Create knowledge response status: {}", status);

        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(format!("API error ({}): {}", status, body));
        }

        let knowledge: Knowledge = response
            .json()
            .await
            .map_err(|e| format!("Failed to parse response: {}", e))?;

        tracing::info!("Created knowledge base: {} ({})", knowledge.name, knowledge.id);
        Ok(knowledge)
    }

    /// 上传文件
    pub async fn upload_file(&self, file_path: &PathBuf, remote_name: &str) -> Result<FileUploadResponse, String> {
        let url = format!("{}/files/", KNOWLEDGE_API_BASE);

        tracing::info!("Uploading file: {} as {}", file_path.display(), remote_name);

        // 读取文件内容
        let file_content = std::fs::read(file_path)
            .map_err(|e| format!("Failed to read file {}: {}", file_path.display(), e))?;

        // 构建 multipart form
        let part = reqwest::multipart::Part::bytes(file_content)
            .file_name(remote_name.to_string());

        let form = reqwest::multipart::Form::new()
            .part("file", part);

        let response = self.client
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.web_token))
            .multipart(form)
            .timeout(std::time::Duration::from_secs(60))
            .send()
            .await
            .map_err(|e| format!("Upload request failed: {}", e))?;

        let status = response.status();
        tracing::info!("Upload response status: {}", status);

        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(format!("Upload failed ({}): {}", status, body));
        }

        let result: FileUploadResponse = response
            .json()
            .await
            .map_err(|e| format!("Failed to parse upload response: {}", e))?;

        tracing::info!("Uploaded file: {} -> {}", remote_name, result.id);
        Ok(result)
    }

    /// 添加文件到知识库
    pub async fn add_file_to_knowledge(&self, knowledge_id: &str, file_id: &str) -> Result<(), String> {
        let url = format!("{}/knowledge/{}/file/add", KNOWLEDGE_API_BASE, knowledge_id);

        tracing::info!("Adding file {} to knowledge {}", file_id, knowledge_id);

        let body = serde_json::json!({
            "file_id": file_id
        });

        let response = self.client
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.web_token))
            .header("Content-Type", "application/json")
            .timeout(std::time::Duration::from_secs(30))
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Request failed: {}", e))?;

        let status = response.status();
        tracing::info!("Add file response status: {}", status);

        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(format!("API error ({}): {}", status, body));
        }

        tracing::info!("File {} added to knowledge {}", file_id, knowledge_id);
        Ok(())
    }

    /// 计算文件 Git blob hash
    pub fn compute_file_hash(file_path: &PathBuf) -> Result<String, String> {
        let content = std::fs::read(file_path)
            .map_err(|e| format!("Failed to read file: {}", e))?;

        // 使用 BlobStore 的 Git blob hash 计算
        Ok(BlobStore::content_hash(&content))
    }
}