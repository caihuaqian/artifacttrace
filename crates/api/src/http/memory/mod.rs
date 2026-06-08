//! HTTP Memory API - 记忆系统的 HTTP 入口
//!
//! 负责：
//! - 注册 memory 相关 REST handler
//! - 对外暴露可被 routes.rs 挂载的 HTTP 函数
//!
//! 注意：这里不写真正的记忆导入逻辑。HTTP 层只做“接请求、回响应”，
//! 真正干活的代码放在 `artifacttrace_memory`。

mod import_runs;
mod markdown_files;

pub use import_runs::create_import_run;
pub use markdown_files::{get_markdown_file, list_markdown_files, update_markdown_file};
