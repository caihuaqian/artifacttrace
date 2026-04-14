//! HTTP API 模块
//!
//! 提供 REST API 用于文件操作等

pub mod files;
pub mod models;
pub mod docs;

pub use files::{read_file, write_file, delete_file, head_file};
pub use models::fetch_models;
pub use docs::{get_user_guide, get_user_guide_image};