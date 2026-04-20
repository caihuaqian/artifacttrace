//! HTTP Templates API
//!
//! GET /api/templates - List all templates from workspace/templates directory
//!
//! Configuration file: {workspace}/templates/templates.json
//!
//! Format:
//! ```json
//! {
//!   "templates": [
//!     {
//!       "id": "paper",
//!       "name": "paper",
//!       "description": "调研工作的模板",
//!       "directory": "survey",
//!       "agent": "阿排",
//!       "exists": true
//!     }
//!   ]
//! }
//! ```

use actix_web::{HttpResponse, Responder};
use serde::{Deserialize, Serialize};
use crate::config::get_workspace_root;

/// Templates configuration file format
#[derive(Debug, Serialize, Deserialize, Default)]
struct TemplatesConfig {
    templates: Vec<TemplateInfo>,
}

/// Template metadata (used in config and API response)
#[derive(Debug, Serialize, Deserialize)]
pub struct TemplateInfo {
    /// Template ID (unique identifier)
    pub id: String,
    /// Template display name
    pub name: String,
    /// Template description
    #[serde(default)]
    pub description: Option<String>,
    /// Template directory name (relative to templates/)
    pub directory: String,
    /// Default agent for this template
    #[serde(default)]
    pub agent: Option<String>,
    /// Template directory exists on disk
    #[serde(default)]
    pub exists: bool,
}

/// List all templates GET /api/templates
pub async fn list_templates() -> impl Responder {
    let workspace_root = get_workspace_root();
    let templates_dir = workspace_root.join("templates");

    // If templates directory doesn't exist, return empty list
    if !templates_dir.exists() || !templates_dir.is_dir() {
        return HttpResponse::Ok().json(serde_json::json!({
            "templates": []
        }));
    }

    // Read templates.json configuration
    let config_path = templates_dir.join("templates.json");
    let config: TemplatesConfig = if config_path.exists() {
        match std::fs::read_to_string(&config_path) {
            Ok(content) => {
                match serde_json::from_str(&content) {
                    Ok(cfg) => cfg,
                    Err(e) => {
                        tracing::warn!("Failed to parse templates.json: {}", e);
                        TemplatesConfig::default()
                    }
                }
            }
            Err(e) => {
                tracing::warn!("Failed to read templates.json: {}", e);
                TemplatesConfig::default()
            }
        }
    } else {
        // No config file, scan directories and create default entries
        scan_template_directories(&templates_dir)
    };

    HttpResponse::Ok().json(serde_json::json!({
        "templates": config.templates
    }))
}

/// Scan template directories and create default config entries
fn scan_template_directories(templates_dir: &std::path::PathBuf) -> TemplatesConfig {
    let mut templates = Vec::new();

    if let Ok(entries) = std::fs::read_dir(templates_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            // Skip non-directories and config file
            if path.is_dir() {
                let dir_name = path.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("unknown");

                templates.push(TemplateInfo {
                    id: dir_name.to_string(),
                    name: dir_name.to_string(),
                    description: None,
                    directory: dir_name.to_string(),
                    agent: None,
                    exists: true,
                });
            }
        }
    }

    // Sort by directory name
    templates.sort_by(|a, b| a.directory.cmp(&b.directory));

    TemplatesConfig { templates }
}