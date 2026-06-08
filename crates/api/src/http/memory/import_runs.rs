//! Memory import run HTTP handler - 创建一次外部记忆导入运行
//!
//! POST /api/memory/import-runs
//!
//! 这一层只负责 HTTP 相关工作：
//! 1. 解析前端传来的 JSON
//! 2. 组装业务层需要的 input
//! 3. 调用 `artifacttrace_memory::import`
//! 4. 把业务结果转换成统一 JSON response
//!
//! 真正的 source 校验、import_run_id 生成、文件落盘都在业务层完成。

use actix_web::{http::StatusCode, web, HttpResponse, Responder};
use serde::{Deserialize, Serialize};

use crate::config::get_workspace_root;
use artifacttrace_memory::import::{CreateImportRunInput, ImportRunSourceInput, MemoryImportError};

#[derive(Debug, Deserialize)]
pub struct CreateImportRunRequest {
    /// 本次要导入的外部来源列表。
    ///
    /// 第一版只允许一个来源：`qwen`。
    /// `default` 的作用是：如果前端没传 sources，反序列化仍然成功，
    /// 后续业务层会返回更明确的 `INVALID_PARAMS`。
    #[serde(default)]
    pub sources: Vec<ImportRunSourceRequest>,
}

#[derive(Debug, Deserialize)]
pub struct ImportRunSourceRequest {
    /// 外部来源类型，例如 `qwen`。
    ///
    /// 第一版只支持 `qwen`，后续可以扩展 `chatgpt`。
    #[serde(default)]
    pub source_type: String,
}

/// 统一 HTTP API 响应结构。
///
/// 和 `schedule/API设计4.md` 中约定一致：
/// - success: 本次请求业务上是否成功
/// - payload: 成功时的数据
/// - error: 失败时的错误码和提示
/// - timestamp: 后端响应时间，epoch milliseconds
#[derive(Debug, Serialize)]
struct ApiResponse<T> {
    success: bool,
    payload: Option<T>,
    error: Option<ApiErrorBody>,
    timestamp: i64,
}

/// 统一错误响应体。
#[derive(Debug, Serialize)]
struct ApiErrorBody {
    code: String,
    message: String,
}

/// 创建一次 memory import run。
///
/// 这里是 HTTP handler，也就是“接口门口”：
/// - 参数类型是 `web::Json<CreateImportRunRequest>`，表示 Actix 已经帮我们解析 JSON
/// - 返回 `impl Responder`，表示这个函数会返回一个 HTTP response
pub async fn create_import_run(req: web::Json<CreateImportRunRequest>) -> impl Responder {
    // workspace_root 是整个 ArtifactTrace 工作区根目录。
    // 导入结果会写到 {workspace}/memory/import_runs/{import_run_id}/。
    let workspace_root = get_workspace_root();

    // HTTP request 类型不要直接传给业务层。
    // 这里转换成 memory import 自己的 input，让 HTTP 层和业务层解耦。
    let input = CreateImportRunInput {
        sources: req
            .sources
            .iter()
            .map(|source| ImportRunSourceInput {
                source_type: source.source_type.clone(),
            })
            .collect(),
    };
    let l1_llm = match crate::ws::methods::run::utils::create_llm_provider(&workspace_root, None) {
        Ok(provider) => Some(provider),
        Err(err) => {
            tracing::warn!(
                "Memory import will run L1 promotion without LLM extractor: {}",
                err
            );
            None
        }
    };

    // 业务层返回 Result：
    // - Ok(payload): 导入创建成功，返回 200 + success=true
    // - Err(err): 参数或写文件失败，根据错误类型转成对应 HTTP status
    match artifacttrace_memory::import::create_import_run_with_l1_llm(
        &workspace_root,
        input,
        l1_llm,
    )
    .await
    {
        Ok(payload) => HttpResponse::Ok().json(success_response(payload)),
        Err(err) => {
            let status = memory_import_http_status(&err);
            HttpResponse::build(status).json(error_response(err))
        }
    }
}

/// 构造成功响应。
fn success_response<T: Serialize>(payload: T) -> ApiResponse<T> {
    ApiResponse {
        success: true,
        payload: Some(payload),
        error: None,
        timestamp: chrono::Utc::now().timestamp_millis(),
    }
}

/// 构造失败响应。
///
/// 这里固定返回 `ApiResponse<serde_json::Value>`，是为了避免 Rust 无法从
/// `payload: None` 推断泛型 T 的类型。
fn error_response(err: MemoryImportError) -> ApiResponse<serde_json::Value> {
    ApiResponse {
        success: false,
        payload: None,
        error: Some(ApiErrorBody {
            code: err.code().to_string(),
            message: err.message(),
        }),
        timestamp: chrono::Utc::now().timestamp_millis(),
    }
}

fn memory_import_http_status(err: &MemoryImportError) -> StatusCode {
    match err {
        MemoryImportError::InvalidParams
        | MemoryImportError::UnsupportedSource { .. }
        | MemoryImportError::DuplicateSource { .. } => StatusCode::BAD_REQUEST,
        MemoryImportError::SourceLoginRequired { .. } => StatusCode::CONFLICT,
        MemoryImportError::BrowserUnavailable { .. }
        | MemoryImportError::PlaywrightFailed { .. } => StatusCode::SERVICE_UNAVAILABLE,
        MemoryImportError::SourceCollectFailed { .. } => StatusCode::BAD_GATEWAY,
        MemoryImportError::TencentDbSeedFailed { .. } => StatusCode::BAD_GATEWAY,
        MemoryImportError::CreateFailed { .. }
        | MemoryImportError::StorageFailed { .. }
        | MemoryImportError::MemoryIngestFailed { .. } => StatusCode::INTERNAL_SERVER_ERROR,
    }
}
