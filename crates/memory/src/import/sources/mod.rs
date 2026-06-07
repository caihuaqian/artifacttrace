//! Source adapters for external memory import.
//!
//! 每个外部来源一个 adapter：
//! - qwen/: 负责 Qwen
//! - 后续 chatgpt.rs: 负责 ChatGPT
//!
//! adapter 的职责是把外部网页/接口的原始数据转换成统一的
//! `ExternalConversation`。

pub mod qwen;
