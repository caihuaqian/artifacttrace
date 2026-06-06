//! HTTP API 模块
//!
//! 提供 REST API 用于文件操作等

pub mod files;
pub mod models;
pub mod docs;
pub mod versions;
pub mod templates;
pub mod oauth;

pub use files::{read_file, write_file, delete_file, head_file, move_file};
pub use models::fetch_models;
pub use docs::{get_user_guide, get_user_guide_image};
pub use versions::{list_versions, get_version_content, restore_version, delete_version};
pub use templates::list_templates;
pub use oauth::{oauth_callback, oauth_status, oauth_logout};