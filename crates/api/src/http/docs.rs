//! Docs HTTP API
//!
//! Serve user guide documentation files

use actix_web::{web, HttpRequest, HttpResponse, Responder};
use std::path::PathBuf;
use std::sync::Arc;
use crate::config::get_workspace_root;

/// Docs directory relative to workspace root
const DOCS_DIR: &str = "docs/user-guide";

/// Get the docs directory path
fn get_docs_dir() -> PathBuf {
    // Docs are directly in workspace root, not in artifacttrace subdirectory
    let workspace_root = get_workspace_root();
    workspace_root.join(DOCS_DIR)
}

/// Get user guide document content
///
/// GET /api/docs/user-guide?name={name}&lang={lang}
///
/// Returns markdown content from docs/user-guide/{name}_{lang}.md
pub async fn get_user_guide(
    req: HttpRequest,
    query: web::Query<DocQuery>,
) -> impl Responder {
    let docs_dir = get_docs_dir();

    let name = &query.name;
    let lang = &query.lang;

    // Build filename: {name}_{lang}.md
    let filename = format!("{}_{}.md", name, lang);
    let file_path = docs_dir.join(filename);

    tracing::debug!("Looking for doc: {:?}", file_path);

    if !file_path.exists() {
        // Try fallback language
        let fallback_lang = if lang == "zh" { "en" } else { "zh" };
        let fallback_filename = format!("{}_{}.md", name, fallback_lang);
        let fallback_path = docs_dir.join(fallback_filename);

        if fallback_path.exists() {
            tracing::debug!("Using fallback doc: {:?}", fallback_path);
            return serve_markdown_file(&fallback_path);
        }

        return HttpResponse::NotFound()
            .content_type("text/plain")
            .body("Document not found");
    }

    serve_markdown_file(&file_path)
}

/// Serve a markdown file
fn serve_markdown_file(path: &PathBuf) -> HttpResponse {
    match std::fs::read_to_string(path) {
        Ok(content) => HttpResponse::Ok()
            .content_type("text/markdown; charset=utf-8")
            .body(content),
        Err(e) => {
            tracing::error!("Failed to read doc file {:?}: {}", path, e);
            HttpResponse::InternalServerError()
                .body("Failed to read document")
        }
    }
}

/// Serve user guide image
///
/// GET /api/docs/user-guide/images/{filename}
pub async fn get_user_guide_image(
    req: HttpRequest,
    path: web::Path<String>,
) -> impl Responder {
    let docs_dir = get_docs_dir();
    let filename = path.into_inner();

    // Security: prevent path traversal
    if filename.contains("..") || filename.contains("/") || filename.contains("\\") {
        return HttpResponse::BadRequest().body("Invalid filename");
    }

    let file_path = docs_dir.join("images").join(&filename);

    tracing::debug!("Looking for image: {:?}", file_path);

    if !file_path.exists() {
        return HttpResponse::NotFound().body("Image not found");
    }

    // Determine content type from extension
    let content_type = match file_path.extension().and_then(|e| e.to_str()) {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("webp") => "image/webp",
        _ => "application/octet-stream",
    };

    match std::fs::read(&file_path) {
        Ok(data) => HttpResponse::Ok()
            .content_type(content_type)
            .body(data),
        Err(e) => {
            tracing::error!("Failed to read image {:?}: {}", file_path, e);
            HttpResponse::InternalServerError().body("Failed to read image")
        }
    }
}

/// Query parameters for doc request
#[derive(serde::Deserialize)]
pub struct DocQuery {
    /// Document name (e.g., "quick-start")
    name: String,
    /// Language code (e.g., "zh" or "en")
    lang: String,
}