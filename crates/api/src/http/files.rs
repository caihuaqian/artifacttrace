//! HTTP 文件操作接口
//!
//! 提供 REST API 用于文件读写，支持大文件传输

use actix_web::{web, HttpRequest, HttpResponse, Responder};
use std::path::PathBuf;
use crate::config::get_workspace_root;
use artifacttrace_workspace::BlobStore;
use artifacttrace_core::{CommitType, BlobInfo};

/// 文件大小限制 (100MB)
const MAX_FILE_SIZE: usize = 100 * 1024 * 1024;

/// 读取文件 GET /api/files/{task_id}/{path:.*}
pub async fn read_file(
    req: HttpRequest,
    path: web::Path<(String, String)>,
) -> impl Responder {
    let (task_id, file_path) = path.into_inner();
    let workspace_root = get_workspace_root();
    let task_dir = workspace_root.join("tasks").join(&task_id);

    // 检查 task 是否存在
    if !task_dir.exists() || !task_dir.is_dir() {
        return HttpResponse::NotFound().json(serde_json::json!({
            "error": "TASK_NOT_FOUND",
            "message": format!("Task {} not found", task_id)
        }));
    }

    // 安全检查：防止路径遍历
    if file_path.contains("..") || file_path.starts_with('/') {
        return HttpResponse::BadRequest().json(serde_json::json!({
            "error": "INVALID_PATH",
            "message": "Path traversal not allowed"
        }));
    }

    let full_path = task_dir.join(&file_path);

    // 检查文件是否存在
    if !full_path.exists() {
        return HttpResponse::NotFound().json(serde_json::json!({
            "error": "FILE_NOT_FOUND",
            "message": format!("File {} not found", file_path)
        }));
    }

    if !full_path.is_file() {
        return HttpResponse::BadRequest().json(serde_json::json!({
            "error": "NOT_A_FILE",
            "message": format!("{} is not a file", file_path)
        }));
    }

    // 检查 Range 请求
    if let Some(range_header) = req.headers().get("Range") {
        if let Ok(range_str) = range_header.to_str() {
            return handle_range_request(&full_path, range_str);
        }
    }

    // 普通请求：返回整个文件
    // 直接读取文件内容返回，确保 Content-Type 带 charset
    match std::fs::read(&full_path) {
        Ok(content) => {
            let content_type = get_content_type_with_charset(&full_path);

            HttpResponse::Ok()
                .insert_header(("Content-Type", content_type))
                .insert_header(("Content-Length", content.len()))
                .insert_header(("Cache-Control", "no-cache, no-store, must-revalidate"))
                .insert_header(("Pragma", "no-cache"))
                .insert_header(("Expires", "0"))
                .body(content)
        }
        Err(e) => HttpResponse::InternalServerError().json(serde_json::json!({
            "error": "INTERNAL_ERROR",
            "message": format!("Failed to read file: {}", e)
        })),
    }
}

/// 获取带 charset 的 Content-Type
fn get_content_type_with_charset(path: &PathBuf) -> String {
    match path.extension().and_then(|e| e.to_str()) {
        Some("json") => "application/json; charset=utf-8",
        Some("yaml") | Some("yml") => "text/yaml; charset=utf-8",
        Some("md") => "text/markdown; charset=utf-8",
        Some("txt") => "text/plain; charset=utf-8",
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "application/javascript; charset=utf-8",
        Some("ts") => "application/typescript; charset=utf-8",
        Some("svg") => "image/svg+xml; charset=utf-8",
        Some("xml") => "application/xml; charset=utf-8",
        // 图片类型
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("bmp") => "image/bmp",
        Some("ico") => "image/x-icon",
        // 文档类型
        Some("pdf") => "application/pdf",
        // 表格类型
        Some("xls") => "application/vnd.ms-excel",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("csv") => "text/csv",
        // 其他
        Some("zip") => "application/zip",
        _ => "application/octet-stream",
    }.to_string()
}

/// 处理 Range 请求
fn handle_range_request(file_path: &PathBuf, range_str: &str) -> HttpResponse {
    // 解析 Range: bytes=0-1023
    if !range_str.starts_with("bytes=") {
        return HttpResponse::BadRequest().json(serde_json::json!({
            "error": "INVALID_RANGE",
            "message": "Invalid Range header format"
        }));
    }

    let range_part = &range_str[6..]; // 去掉 "bytes="
    let parts: Vec<&str> = range_part.split('-').collect();
    if parts.len() != 2 {
        return HttpResponse::BadRequest().json(serde_json::json!({
            "error": "INVALID_RANGE",
            "message": "Invalid Range header format"
        }));
    }

    let start: u64 = parts[0].parse().unwrap_or(0);
    let file_size = match std::fs::metadata(file_path) {
        Ok(meta) => meta.len(),
        Err(_) => return HttpResponse::InternalServerError().finish(),
    };

    let end: u64 = if parts[1].is_empty() {
        file_size - 1
    } else {
        parts[1].parse().unwrap_or(file_size - 1)
    };

    // 读取指定范围
    match std::fs::File::open(file_path) {
        Ok(mut file) => {
            use std::io::{Seek, SeekFrom, Read};
            let length = (end - start + 1) as usize;
            let mut buffer = vec![0u8; length];

            if let Err(e) = file.seek(SeekFrom::Start(start)) {
                return HttpResponse::InternalServerError().json(serde_json::json!({
                    "error": "SEEK_ERROR",
                    "message": format!("Failed to seek: {}", e)
                }));
            }

            match file.read_exact(&mut buffer) {
                Ok(_) => HttpResponse::PartialContent()
                    .insert_header(("Content-Range", format!("bytes {}-{}/{}", start, end, file_size)))
                    .insert_header(("Content-Length", length))
                    .insert_header(("Content-Type", "application/octet-stream"))
                    .body(buffer),
                Err(e) => HttpResponse::InternalServerError().json(serde_json::json!({
                    "error": "READ_ERROR",
                    "message": format!("Failed to read range: {}", e)
                })),
            }
        }
        Err(e) => HttpResponse::InternalServerError().json(serde_json::json!({
            "error": "OPEN_ERROR",
            "message": format!("Failed to open file: {}", e)
        })),
    }
}

/// 写入文件 PUT /api/files/{task_id}/{path:.*}
pub async fn write_file(
    path: web::Path<(String, String)>,
    body: web::Bytes,
) -> impl Responder {
    let (task_id, file_path) = path.into_inner();
    let workspace_root = get_workspace_root();
    let task_dir = workspace_root.join("tasks").join(&task_id);

    // 检查 task 是否存在
    if !task_dir.exists() || !task_dir.is_dir() {
        return HttpResponse::NotFound().json(serde_json::json!({
            "error": "TASK_NOT_FOUND",
            "message": format!("Task {} not found", task_id)
        }));
    }

    // 安全检查：防止路径遍历
    if file_path.contains("..") || file_path.starts_with('/') {
        return HttpResponse::BadRequest().json(serde_json::json!({
            "error": "INVALID_PATH",
            "message": "Path traversal not allowed"
        }));
    }

    // 检查文件大小
    if body.len() > MAX_FILE_SIZE {
        return HttpResponse::PayloadTooLarge().json(serde_json::json!({
            "error": "FILE_TOO_LARGE",
            "message": format!("File size exceeds limit ({}MB)", MAX_FILE_SIZE / 1024 / 1024)
        }));
    }

    let full_path = task_dir.join(&file_path);

    // 确保父目录存在
    if let Some(parent) = full_path.parent() {
        if !parent.exists() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                return HttpResponse::InternalServerError().json(serde_json::json!({
                    "error": "CREATE_DIR_ERROR",
                    "message": format!("Failed to create parent directory: {}", e)
                }));
            }
        }
    }

    // 写入文件
    match std::fs::write(&full_path, &body) {
        Ok(_) => {
            // Commit 版本到 BlobStore
            let blob_info = commit_manual_version(&task_dir, &file_path, &body);

            HttpResponse::Ok().json(serde_json::json!({
                "success": true,
                "task_id": task_id,
                "path": file_path,
                "size": body.len(),
                "blob_id": blob_info.map(|b| b.blob_id)
            }))
        }
        Err(e) => HttpResponse::InternalServerError().json(serde_json::json!({
            "error": "WRITE_ERROR",
            "message": format!("Failed to write file: {}", e)
        })),
    }
}

/// 手动保存时 commit 版本到 BlobStore
fn commit_manual_version(
    task_dir: &PathBuf,
    relative_path: &str,
    content: &[u8],
) -> Option<BlobInfo> {
    // 初始化 BlobStore
    let store = BlobStore::new(task_dir).ok()?;

    // Commit 版本（手动保存）
    let info = store.commit(
        relative_path,
        content,
        &format!("manual_{}", chrono::Local::now().format("%Y%m%d_%H%M%S")),
        CommitType::User,
        Some("手动保存"),
    ).ok();

    if let Some(ref blob) = info {
        tracing::info!(
            "Manual save committed: {} -> blob_id={}, size={}",
            relative_path, blob.blob_id, blob.size
        );
    }

    info
}

/// 删除文件 DELETE /api/files/{task_id}/{path:.*}
pub async fn delete_file(path: web::Path<(String, String)>) -> impl Responder {
    let (task_id, file_path) = path.into_inner();
    let workspace_root = get_workspace_root();
    let task_dir = workspace_root.join("tasks").join(&task_id);

    // 检查 task 是否存在
    if !task_dir.exists() || !task_dir.is_dir() {
        return HttpResponse::NotFound().json(serde_json::json!({
            "error": "TASK_NOT_FOUND",
            "message": format!("Task {} not found", task_id)
        }));
    }

    // 安全检查：防止路径遍历
    if file_path.contains("..") || file_path.starts_with('/') {
        return HttpResponse::BadRequest().json(serde_json::json!({
            "error": "INVALID_PATH",
            "message": "Path traversal not allowed"
        }));
    }

    let full_path = task_dir.join(&file_path);

    // 检查路径是否存在
    if !full_path.exists() {
        return HttpResponse::NotFound().json(serde_json::json!({
            "error": "FILE_NOT_FOUND",
            "message": format!("{} not found", file_path)
        }));
    }

    // 删除文件或目录
    let result = if full_path.is_file() {
        std::fs::remove_file(&full_path)
    } else {
        std::fs::remove_dir_all(&full_path)
    };

    match result {
        Ok(_) => HttpResponse::Ok().json(serde_json::json!({
            "success": true,
            "deleted": true,
            "path": file_path
        })),
        Err(e) => HttpResponse::InternalServerError().json(serde_json::json!({
            "error": "DELETE_ERROR",
            "message": format!("Failed to delete: {}", e)
        })),
    }
}

/// 获取文件元信息 HEAD /api/files/{task_id}/{path:.*}
pub async fn head_file(path: web::Path<(String, String)>) -> impl Responder {
    let (task_id, file_path) = path.into_inner();
    let workspace_root = get_workspace_root();
    let task_dir = workspace_root.join("tasks").join(&task_id);

    // 检查 task 是否存在
    if !task_dir.exists() || !task_dir.is_dir() {
        return HttpResponse::NotFound().finish();
    }

    // 安全检查
    if file_path.contains("..") || file_path.starts_with('/') {
        return HttpResponse::BadRequest().finish();
    }

    let full_path = task_dir.join(&file_path);

    if !full_path.exists() {
        return HttpResponse::NotFound().finish();
    }

    match std::fs::metadata(&full_path) {
        Ok(meta) => {
            let content_type = guess_content_type(&full_path);
            let last_modified = meta.modified().ok()
                .map(|t| {
                    use std::time::UNIX_EPOCH;
                    let duration = t.duration_since(UNIX_EPOCH).unwrap_or_default();
                    chrono::DateTime::from_timestamp(duration.as_secs() as i64, 0)
                        .map(|dt| dt.format("%a, %d %b %Y %H:%M:%S GMT").to_string())
                        .unwrap_or_default()
                })
                .unwrap_or_default();

            HttpResponse::Ok()
                .insert_header(("Content-Length", meta.len()))
                .insert_header(("Content-Type", content_type))
                .insert_header(("Last-Modified", last_modified))
                .finish()
        }
        Err(_) => HttpResponse::InternalServerError().finish(),
    }
}

/// 移动/重命名文件 POST /api/files/{task_id}/move
/// Body: { source: "path/to/source", dest: "path/to/dest" }
pub async fn move_file(
    path: web::Path<String>,
    body: web::Json<MoveFileRequest>,
) -> impl Responder {
    let task_id = path.into_inner();
    let workspace_root = get_workspace_root();
    let task_dir = workspace_root.join("tasks").join(&task_id);

    // 检查 task 是否存在
    if !task_dir.exists() || !task_dir.is_dir() {
        return HttpResponse::NotFound().json(serde_json::json!({
            "error": "TASK_NOT_FOUND",
            "message": format!("Task {} not found", task_id)
        }));
    }

    // 安全检查：防止路径遍历
    if body.source.contains("..") || body.source.starts_with('/')
        || body.dest.contains("..") || body.dest.starts_with('/') {
        return HttpResponse::BadRequest().json(serde_json::json!({
            "error": "INVALID_PATH",
            "message": "Path traversal not allowed"
        }));
    }

    let source_path = task_dir.join(&body.source);
    let dest_path = task_dir.join(&body.dest);

    // 检查源路径是否存在
    if !source_path.exists() {
        return HttpResponse::NotFound().json(serde_json::json!({
            "error": "SOURCE_NOT_FOUND",
            "message": format!("Source {} not found", body.source)
        }));
    }

    // 检查目标路径是否已存在
    if dest_path.exists() {
        return HttpResponse::Conflict().json(serde_json::json!({
            "error": "DEST_EXISTS",
            "message": format!("Destination {} already exists", body.dest)
        }));
    }

    // 确保目标目录存在
    if let Some(parent) = dest_path.parent() {
        if !parent.exists() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                return HttpResponse::InternalServerError().json(serde_json::json!({
                    "error": "CREATE_DIR_ERROR",
                    "message": format!("Failed to create destination directory: {}", e)
                }));
            }
        }
    }

    // 执行移动
    match std::fs::rename(&source_path, &dest_path) {
        Ok(_) => HttpResponse::Ok().json(serde_json::json!({
            "success": true,
            "source": body.source,
            "dest": body.dest
        })),
        Err(e) => HttpResponse::InternalServerError().json(serde_json::json!({
            "error": "MOVE_ERROR",
            "message": format!("Failed to move: {}", e)
        })),
    }
}

/// 移动文件请求参数
#[derive(serde::Deserialize)]
pub struct MoveFileRequest {
    /// 源路径（相对于 task 目录）
    pub source: String,
    /// 目标路径（相对于 task 目录）
    pub dest: String,
}

/// 根据文件扩展名猜测 Content-Type
fn guess_content_type(path: &PathBuf) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("json") => "application/json",
        Some("yaml") | Some("yml") => "text/yaml",
        Some("md") => "text/markdown",
        Some("txt") => "text/plain",
        Some("html") => "text/html",
        Some("css") => "text/css",
        Some("js") => "application/javascript",
        Some("ts") => "application/typescript",
        // 图片类型
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("webp") => "image/webp",
        Some("bmp") => "image/bmp",
        Some("ico") => "image/x-icon",
        // 文档类型
        Some("pdf") => "application/pdf",
        // 表格类型
        Some("xls") => "application/vnd.ms-excel",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("csv") => "text/csv",
        // 其他
        Some("zip") => "application/zip",
        _ => "application/octet-stream",
    }
}