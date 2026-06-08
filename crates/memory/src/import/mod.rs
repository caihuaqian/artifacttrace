//! External memory import service - 外部对话导入服务
//!
//! 第一版只跑通最小闭环：
//! 1. 校验 source，只允许 qwen
//! 2. 生成 import_run_id
//! 3. 通过 Qwen adapter 抓取当前可见的一批历史对话
//! 4. 写 ExternalConversation 到 memory/import_runs
//! 5. 写入 MemoryEngine/L0
//! 6. 返回导入统计、L0 写入结果和 output_file
//!
//! 当前 Qwen adapter 使用 Playwright CLI 连接本地 Chrome CDP。

mod orchestrator;
mod sources;
mod storage;
mod types;

// 对外只暴露 create_import_run 和必要类型。
// 子模块内部怎么拆，HTTP 层不需要知道。
pub use orchestrator::{create_import_run, create_import_run_with_l1_llm};
pub use types::{
    CreateImportRunInput, CreateImportRunPayload, ExternalConversation,
    ExternalConversationBatchFile, ExternalConversationRound, ExternalMessage, ExternalMessageRole,
    ImportBatchRunResult, ImportRunSourceInput, ImportSourceRunResult, MemoryImportError,
};
