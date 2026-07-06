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

/// 在系统文件管理器中打开 请求参数
#[derive(serde::Deserialize)]
pub struct OpenInFileManagerRequest {
    /// 文件/文件夹的相对路径（相对于 task 目录）
    pub path: String,
}

/// 在系统文件管理器中打开 POST /api/files/{task_id}/open_in_file_manager
///
/// Body: `{ "path": "rel/path" }`
///
/// - 文件：在文件管理器中定位并选中该文件（macOS `open -R` / Windows `explorer /select,`）
/// - 文件夹：直接打开该文件夹（macOS `open` / Windows `explorer` / Linux `xdg-open`）
pub async fn open_in_file_manager(
    path: web::Path<String>,
    body: web::Json<OpenInFileManagerRequest>,
) -> impl Responder {
    let task_id = path.into_inner();
    let workspace_root = get_workspace_root();
    let task_dir = workspace_root.join("tasks").join(&task_id);

    if !task_dir.exists() || !task_dir.is_dir() {
        return HttpResponse::NotFound().json(serde_json::json!({
            "error": "TASK_NOT_FOUND",
            "message": format!("Task {} not found", task_id)
        }));
    }

    let rel = body.path.trim();
    if rel.contains("..") || rel.starts_with('/') {
        return HttpResponse::BadRequest().json(serde_json::json!({
            "error": "INVALID_PATH",
            "message": "Path traversal not allowed"
        }));
    }

    let full = task_dir.join(rel);
    if !full.exists() {
        return HttpResponse::NotFound().json(serde_json::json!({
            "error": "FILE_NOT_FOUND",
            "message": format!("{} not found", rel)
        }));
    }

    let abs = full.to_string_lossy().to_string();
    let is_dir = full.is_dir();
    tracing::info!(
        "[open_in_file_manager] task={} path={} abs={} is_dir={}",
        task_id, rel, abs, is_dir
    );

    // 跨平台调用系统文件管理器（spawn 后不等待，立即返回；文件管理器是长驻 GUI）
    let spawn_result = {
        #[cfg(target_os = "macos")]
        {
            if is_dir {
                std::process::Command::new("open").arg(&abs).spawn()
            } else {
                std::process::Command::new("open").arg("-R").arg(&abs).spawn()
            }
        }
        #[cfg(target_os = "windows")]
        {
            if is_dir {
                std::process::Command::new("explorer").arg(&abs).spawn()
            } else {
                std::process::Command::new("explorer")
                    .arg(format!("/select,{}", abs))
                    .spawn()
            }
        }
        #[cfg(target_os = "linux")]
        {
            let target = if is_dir {
                abs.clone()
            } else {
                full.parent()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|| abs.clone())
            };
            std::process::Command::new("xdg-open").arg(target).spawn()
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
        {
            Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "unsupported platform",
            ))
        }
    };

    match spawn_result {
        Ok(_child) => HttpResponse::Ok().json(serde_json::json!({
            "success": true,
            "absolute_path": abs,
            "is_dir": is_dir,
        })),
        Err(e) => HttpResponse::InternalServerError().json(serde_json::json!({
            "error": "OPEN_FAILED",
            "message": format!("failed to launch file manager: {}", e)
        })),
    }
}

/// 复制文件到剪贴板请求参数
#[derive(serde::Deserialize)]
pub struct CopyToClipboardRequest {
    /// 单个文件相对路径（相对于 task 目录）
    pub path: Option<String>,
    /// 多个文件相对路径（批量预留）
    pub paths: Option<Vec<String>>,
}

/// 复制文件到系统剪贴板 POST /api/files/{task_id}/copy_to_clipboard
///
/// Body: `{ "path": "rel/path" }` 或 `{ "paths": ["a","b"] }`
///
/// 成功后系统剪贴板里是"文件引用"，可在 Finder/微信/资源管理器里 ⌘V/Ctrl+V 粘出文件。
/// 若平台不支持文件引用写入，则退化为把绝对路径写入文本剪贴板。
pub async fn copy_to_clipboard(
    path: web::Path<String>,
    body: web::Json<CopyToClipboardRequest>,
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

    // 收集相对路径
    let mut rels: Vec<String> = Vec::new();
    if let Some(p) = &body.path {
        rels.push(p.clone());
    }
    if let Some(ps) = &body.paths {
        rels.extend(ps.iter().cloned());
    }
    if rels.is_empty() {
        return HttpResponse::BadRequest().json(serde_json::json!({
            "error": "INVALID_PATH",
            "message": "No path provided"
        }));
    }

    // 安全检查（防止路径遍历）+ 解析绝对路径
    let mut abs: Vec<String> = Vec::new();
    for rel in &rels {
        if rel.contains("..") || rel.starts_with('/') {
            return HttpResponse::BadRequest().json(serde_json::json!({
                "error": "INVALID_PATH",
                "message": "Path traversal not allowed"
            }));
        }
        let full = task_dir.join(rel);
        if !full.exists() {
            return HttpResponse::NotFound().json(serde_json::json!({
                "error": "FILE_NOT_FOUND",
                "message": format!("File {} not found", rel)
            }));
        }
        abs.push(full.to_string_lossy().to_string());
    }

    tracing::info!(
        "[copy_to_clipboard] task_id={} rel_paths={:?} -> abs={:?}",
        task_id, rels, abs
    );

    // 写入系统剪贴板（文件引用），失败则退化为文本路径
    match crate::clipboard::copy_files_to_clipboard(&abs) {
        Ok(count) => {
            tracing::info!(
                "[copy_to_clipboard] success: wrote {} file(s) as file-ref to clipboard",
                count
            );
            HttpResponse::Ok().json(serde_json::json!({
                "success": true,
                "count": count,
                "absolute_paths": abs,
            }))
        }
        Err(e) => {
            tracing::warn!(
                "[copy_to_clipboard] file-ref write failed ({}); fallback to text path",
                e
            );
            match crate::clipboard::copy_text(&abs.join("\n")) {
                Ok(_) => HttpResponse::Ok().json(serde_json::json!({
                    "success": true,
                    "fallback": "text_path",
                    "absolute_paths": abs,
                    "message": "已复制文件绝对路径（文本）"
                })),
                Err(e2) => HttpResponse::InternalServerError().json(serde_json::json!({
                    "error": "CLIPBOARD_ERROR",
                    "message": format!("{}; fallback text also failed: {}", e, e2)
                })),
            }
        }
    }
}

/// 从系统剪贴板粘贴文件请求参数
#[derive(serde::Deserialize)]
pub struct PasteFromClipboardRequest {
    /// 目标目录相对路径（右键 folder 的 node.path；task 根用空串）
    pub dest_dir: String,
}

/// 从系统剪贴板粘贴文件 POST /api/files/{task_id}/paste_from_clipboard
///
/// Body: `{ "dest_dir": "rel/dir" }`
///
/// 优先读剪贴板里的文件引用并拷进 dest_dir（同名自动改名 foo.png→foo_1.png）；
/// 没有文件引用则尝试把剪贴板图片存成 PNG。
/// 返回 `{ "success": true, "kind": "files"|"image"|"none", "pasted": [...], "renamed": [...], "errors": [...] }`
pub async fn paste_from_clipboard(
    path: web::Path<String>,
    body: web::Json<PasteFromClipboardRequest>,
) -> impl Responder {
    let task_id = path.into_inner();
    let workspace_root = get_workspace_root();
    let task_dir = workspace_root.join("tasks").join(&task_id);

    if !task_dir.exists() || !task_dir.is_dir() {
        return HttpResponse::NotFound().json(serde_json::json!({
            "error": "TASK_NOT_FOUND",
            "message": format!("Task {} not found", task_id)
        }));
    }

    let dest_dir_rel = body.dest_dir.trim();
    if dest_dir_rel.contains("..") || dest_dir_rel.starts_with('/') {
        return HttpResponse::BadRequest().json(serde_json::json!({
            "error": "INVALID_PATH",
            "message": "Path traversal not allowed"
        }));
    }
    let dest_abs = if dest_dir_rel.is_empty() {
        task_dir.clone()
    } else {
        task_dir.join(dest_dir_rel)
    };
    if !dest_abs.is_dir() {
        return HttpResponse::BadRequest().json(serde_json::json!({
            "error": "DEST_NOT_DIR",
            "message": format!("Destination {} is not a directory", dest_dir_rel)
        }));
    }

    tracing::info!(
        "[paste_from_clipboard] task={} dest_dir={:?} -> {}",
        task_id, dest_dir_rel, dest_abs.display()
    );

    let mut pasted: Vec<String> = Vec::new();
    let mut renamed: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    // 1) 优先读文件引用
    let files = crate::clipboard::read_files_from_clipboard().unwrap_or_default();
    if !files.is_empty() {
        for src in &files {
            let src_path = std::path::PathBuf::from(src);
            let fname = match src_path.file_name() {
                Some(n) => n.to_os_string(),
                None => {
                    errors.push(format!("skip invalid path: {}", src));
                    continue;
                }
            };
            let original_name = fname.to_string_lossy().to_string();
            let target = unique_dest(&dest_abs, &fname);
            let target_name = target
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if target_name != original_name {
                renamed.push(target_name.clone());
            }
            let copy_result = if src_path.is_dir() {
                copy_recursive(&src_path, &target)
            } else {
                std::fs::copy(&src_path, &target).map(|_| ())
            };
            match copy_result {
                Ok(_) => {
                    let rel = target
                        .strip_prefix(&task_dir)
                        .unwrap_or(&target)
                        .to_string_lossy()
                        .to_string();
                    pasted.push(rel);
                }
                Err(e) => errors.push(format!("{}: {}", src, e)),
            }
        }
        tracing::info!(
            "[paste_from_clipboard] task={} kind=files pasted={} renamed={} errors={}",
            task_id, pasted.len(), renamed.len(), errors.len()
        );
        return HttpResponse::Ok().json(serde_json::json!({
            "success": true,
            "kind": "files",
            "pasted": pasted,
            "renamed": renamed,
            "errors": errors,
        }));
    }

    // 2) 没有文件引用 → 尝试剪贴板图片
    let img_target = unique_dest(&dest_abs, std::ffi::OsStr::new("clipboard_image.png"));
    match crate::clipboard::write_image_to_file(&img_target.to_string_lossy()) {
        Ok(true) => {
            let rel = img_target
                .strip_prefix(&task_dir)
                .unwrap_or(&img_target)
                .to_string_lossy()
                .to_string();
            tracing::info!(
                "[paste_from_clipboard] task={} kind=image pasted={}",
                task_id, rel
            );
            HttpResponse::Ok().json(serde_json::json!({
                "success": true,
                "kind": "image",
                "pasted": [rel],
            }))
        }
        Ok(false) => {
            tracing::info!(
                "[paste_from_clipboard] task={} kind=none (clipboard empty)",
                task_id
            );
            HttpResponse::Ok().json(serde_json::json!({
                "success": true,
                "kind": "none",
                "pasted": [],
            }))
        }
        Err(e) => HttpResponse::InternalServerError().json(serde_json::json!({
            "error": "CLIPBOARD_ERROR",
            "message": format!("image read failed: {}", e)
        })),
    }
}

/// 在 dir 内为 filename 找一个不冲突的名字；冲突则在扩展名前插 _1/_2...
fn unique_dest(dir: &std::path::Path, filename: &std::ffi::OsStr) -> std::path::PathBuf {
    let first = dir.join(filename);
    if !first.exists() {
        return first;
    }
    let path = std::path::Path::new(filename);
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = path.extension().map(|e| e.to_string_lossy().to_string());
    for i in 1..10_000u32 {
        let new_name = match &ext {
            Some(ext) => format!("{}_{}.{}", stem, i, ext),
            None => format!("{}_{}", stem, i),
        };
        let candidate = dir.join(&new_name);
        if !candidate.exists() {
            return candidate;
        }
    }
    // 兜底（几乎不可能到这里）
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    dir.join(format!("clipboard_{}.dat", ms))
}

/// 递归拷贝目录 src -> dst（含符号链接目标，避免拷贝链接本身）
fn copy_recursive(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    if !dst.is_dir() {
        std::fs::create_dir_all(dst)?;
    }
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let target = dst.join(entry.file_name());
        // 用 metadata（跟随符号链接）判断真实类型
        let meta = std::fs::metadata(&path)?;
        if meta.is_dir() {
            copy_recursive(&path, &target)?;
        } else {
            std::fs::copy(&path, target)?;
        }
    }
    Ok(())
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