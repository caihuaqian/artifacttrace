//! HTTP API 模块
//!
//! 提供 REST API 用于文件操作等

pub mod files;

pub use files::{read_file, write_file, delete_file, head_file};