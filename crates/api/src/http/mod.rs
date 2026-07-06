//! HTTP API 模块
//!
//! 提供 REST API 用于文件操作等

pub mod docs;
pub mod files;
pub mod memory;
pub mod models;
pub mod oauth;
pub mod templates;
pub mod versions;
pub mod knowledge_client;
pub mod knowledge;
pub mod artifacts;

pub use docs::{get_user_guide, get_user_guide_image};
pub use files::{copy_to_clipboard, delete_file, head_file, move_file, open_in_file_manager, paste_from_clipboard, read_file, write_file};
pub use memory::{create_import_run, get_markdown_file, list_markdown_files, update_markdown_file};
pub use models::fetch_models;
pub use oauth::{oauth_callback, oauth_logout, oauth_status, set_web_token, refresh_web_token};
pub use templates::list_templates;
pub use versions::{delete_version, get_version_content, list_versions, restore_version};
pub use knowledge_client::OplKnowledgeClient;
pub use knowledge::{knowledge_list, knowledge_status, knowledge_sync, knowledge_refresh_token};
pub use artifacts::{artifacts_list, artifacts_filters, artifacts_reindex};