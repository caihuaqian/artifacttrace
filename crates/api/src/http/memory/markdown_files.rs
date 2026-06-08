//! Memory Markdown HTTP proxy.
//!
//! ArtifactTrace does not read TencentDB-Agent-Memory files directly. This
//! handler proxies the frontend request to the TencentDB memory service and
//! wraps the result in ArtifactTrace's standard API response envelope.

use actix_web::{http::StatusCode, web, HttpResponse, Responder};
use artifacttrace_memory::config::MemoryImportConfig;
use artifacttrace_memory::tencentdb::{
    TencentDbClientError, TencentDbMemoryClient, UpdateMarkdownFileRequest,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
pub struct ListMarkdownFilesQuery {
    #[serde(default)]
    pub view: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MarkdownFilePath {
    pub file_id: String,
}

#[derive(Debug, Serialize)]
struct ApiResponse<T> {
    success: bool,
    payload: Option<T>,
    error: Option<ApiErrorBody>,
    timestamp: i64,
}

#[derive(Debug, Serialize)]
struct ApiErrorBody {
    code: String,
    message: String,
}

pub async fn list_markdown_files(query: web::Query<ListMarkdownFilesQuery>) -> impl Responder {
    let view = query.view.as_deref().unwrap_or("domain");
    if !matches!(view, "domain" | "profile") {
        return HttpResponse::BadRequest().json(error_response(
            "MEMORY_MARKDOWN_INVALID_VIEW",
            "Invalid markdown view. Expected domain or profile",
        ));
    }

    let client = match tencentdb_client() {
        Ok(client) => client,
        Err(message) => {
            return HttpResponse::BadGateway()
                .json(error_response("TENCENTDB_MEMORY_UNAVAILABLE", message));
        }
    };

    match client.list_markdown_files(view).await {
        Ok(payload) => HttpResponse::Ok().json(success_response(payload)),
        Err(err) => client_error_response(err),
    }
}

pub async fn get_markdown_file(path: web::Path<MarkdownFilePath>) -> impl Responder {
    let client = match tencentdb_client() {
        Ok(client) => client,
        Err(message) => {
            return HttpResponse::BadGateway()
                .json(error_response("TENCENTDB_MEMORY_UNAVAILABLE", message));
        }
    };

    match client.get_markdown_file(&path.file_id).await {
        Ok(payload) => HttpResponse::Ok().json(success_response(payload)),
        Err(err) => client_error_response(err),
    }
}

pub async fn update_markdown_file(
    path: web::Path<MarkdownFilePath>,
    body: web::Json<UpdateMarkdownFileRequest>,
) -> impl Responder {
    let client = match tencentdb_client() {
        Ok(client) => client,
        Err(message) => {
            return HttpResponse::BadGateway()
                .json(error_response("TENCENTDB_MEMORY_UNAVAILABLE", message));
        }
    };

    match client
        .update_markdown_file(&path.file_id, &body.into_inner())
        .await
    {
        Ok(payload) => HttpResponse::Ok().json(success_response(payload)),
        Err(err) => client_error_response(err),
    }
}

fn tencentdb_client() -> Result<TencentDbMemoryClient, String> {
    let config = MemoryImportConfig::from_env().tencentdb;
    TencentDbMemoryClient::new(config).map_err(|err| err.to_string())
}

fn success_response<T: Serialize>(payload: T) -> ApiResponse<T> {
    ApiResponse {
        success: true,
        payload: Some(payload),
        error: None,
        timestamp: chrono::Utc::now().timestamp_millis(),
    }
}

fn error_response(
    code: impl Into<String>,
    message: impl Into<String>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse {
        success: false,
        payload: None,
        error: Some(ApiErrorBody {
            code: code.into(),
            message: message.into(),
        }),
        timestamp: chrono::Utc::now().timestamp_millis(),
    }
}

fn client_error_response(err: TencentDbClientError) -> HttpResponse {
    match err {
        TencentDbClientError::Response {
            status,
            code,
            message,
            ..
        } => {
            let status = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY);
            HttpResponse::build(status).json(error_response(
                code.unwrap_or_else(|| "TENCENTDB_MEMORY_ERROR".to_string()),
                message,
            ))
        }
        TencentDbClientError::Request { message, .. } => {
            HttpResponse::BadGateway().json(error_response("TENCENTDB_MEMORY_UNAVAILABLE", message))
        }
        TencentDbClientError::Parse { message, .. } => HttpResponse::BadGateway()
            .json(error_response("TENCENTDB_MEMORY_INVALID_RESPONSE", message)),
    }
}
