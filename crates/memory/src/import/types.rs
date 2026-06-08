use serde::{Deserialize, Serialize};

use crate::engine::IngestConversationsOutput;
use crate::tencentdb::SeedResponse;

pub const QWEN_SOURCE_TYPE: &str = "qwen";

/// 第一版支持的外部导入来源白名单。
///
/// 后续新增 ChatGPT 时，优先在这里加来源，再实现对应 source adapter。
pub const SUPPORTED_IMPORT_SOURCES: &[&str] = &[QWEN_SOURCE_TYPE];

/// 创建导入运行的业务层输入。
///
/// 它和 HTTP request 很像，但刻意分开定义：
/// HTTP 层负责协议格式，业务层只关心“我要导入哪些 source”。
#[derive(Debug, Clone)]
pub struct CreateImportRunInput {
    /// 本次导入运行包含的外部来源。
    pub sources: Vec<ImportRunSourceInput>,
}

/// 单个导入来源。
#[derive(Debug, Clone)]
pub struct ImportRunSourceInput {
    /// 来源类型，例如 `qwen`。
    pub source_type: String,
}

/// 创建导入运行成功后的返回数据。
#[derive(Debug, Clone, Serialize)]
pub struct CreateImportRunPayload {
    /// 本次导入运行 ID。
    ///
    /// 看到这个 ID，就可以去
    /// memory/import_runs/{import_run_id}/ 找导入产物。
    pub import_run_id: String,

    /// 标准化对话文件的位置。
    ///
    /// 第一版先返回相对 workspace 的路径，方便人工验收：
    /// memory/import_runs/{import_run_id}/external_conversations.json
    pub output_file: String,

    /// 导入运行状态。第一版只有 `completed`。
    pub status: String,

    /// 本次请求中实际处理的 source 数量。
    pub source_count: usize,

    /// 本次导入得到的 conversation 总数。
    pub conversation_count: usize,

    /// 本次导入得到的 message 总数。
    pub message_count: usize,

    /// 本次导入实际写入的 batch 数量。
    pub batch_count: usize,

    /// 导入开始时间，ISO 8601 字符串。
    pub started_at: String,

    /// 导入结束时间，ISO 8601 字符串。
    pub finished_at: String,

    /// 每个 batch 写入 MemoryEngine/L0 的结果。
    pub memory_ingests: Vec<IngestConversationsOutput>,

    /// TencentDB `/seed` 写入结果。仅在 `MEMORY_BACKEND=tencentdb-seed` 时返回。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tencentdb_seed: Option<SeedResponse>,

    /// 当前 source 是否还需要继续抓取更旧的对话。
    pub should_continue_import: bool,

    /// 本次导入停止继续抓取的原因。
    pub stop_reason: Option<String>,

    /// 按 source 拆分的结果。
    pub sources: Vec<ImportSourceRunResult>,
}

/// 单个 source 的导入统计。
#[derive(Debug, Clone, Serialize)]
pub struct ImportSourceRunResult {
    /// 来源类型，例如 `qwen`。
    pub source_type: String,

    /// 当前 source 的状态。第一版只有 `completed`。
    pub status: String,

    /// 当前 source 抓到的 conversation 数量。
    pub conversation_count: usize,

    /// 当前 source 抓到的 message 数量。
    pub message_count: usize,

    /// 当前 source 实际写入的 batch 数量。
    pub batch_count: usize,

    /// 当前 source 是否还需要继续抓取更旧的对话。
    pub should_continue_import: bool,

    /// 当前 source 停止继续抓取的原因。
    pub stop_reason: Option<String>,

    /// 当前 source 每个 batch 的结果。
    pub batches: Vec<ImportBatchRunResult>,
}

/// 单个 batch 的导入与 L0 写入结果。
#[derive(Debug, Clone, Serialize)]
pub struct ImportBatchRunResult {
    /// batch 序号，从 1 开始递增。
    pub batch_index: usize,

    /// 当前 batch 抓到的 conversation 数量。
    pub conversation_count: usize,

    /// 当前 batch 抓到的 message 数量。
    pub message_count: usize,

    /// 当前 batch 写入 L0 的 message 数量。
    pub l0_recorded_count: usize,

    /// 当前 batch 被 checkpoint 判定为重复的 message 数量。
    pub duplicate_count: usize,

    /// 当前 batch 写入失败的 item 数量。
    pub failed_count: usize,

    /// 外部来源看起来是否还有下一批。
    pub source_has_more: bool,

    /// MemoryEngine 是否建议继续抓更旧的批次。
    pub memory_wants_more: bool,

    /// 当前 batch 之后是否继续导入。
    pub should_continue_import: bool,

    /// 当前 batch 停止继续导入的原因。
    pub stop_reason: Option<String>,
}

/// external_conversations.json 的顶层文件结构。
///
/// 第一版先把标准化后的外部对话落盘，方便人工检查。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalConversationBatchFile {
    /// 文件结构版本。后续格式变化时递增。
    pub schema_version: u32,

    /// 对应的导入运行 ID。
    pub import_run_id: String,

    /// 来源类型。第一版是 `qwen`。
    pub source_type: String,

    /// 本批数据采集完成时间，ISO 8601 字符串。
    pub collected_at: String,

    /// 当前文件对应的 batch 序号。汇总文件为 None，单 batch 文件为 Some。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch_index: Option<usize>,

    /// 标准化后的外部对话列表。
    pub conversations: Vec<ExternalConversation>,
}

/// 标准化后的外部对话。
///
/// Qwen / ChatGPT 页面结构可以不同，但进入记忆系统前都要转成这个结构。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalConversation {
    /// 外部平台上的对话 ID。
    pub conversation_id: String,

    /// 对话标题。外部平台拿不到时可以为 None。
    pub title: Option<String>,

    /// 对话轮次。
    pub rounds: Vec<ExternalConversationRound>,
}

/// 一轮对话。
///
/// 通常包含一条 user 消息和一条 assistant 消息，但不强制。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalConversationRound {
    /// 当前 conversation 内的轮次序号，从 1 开始递增。
    pub round_index: usize,

    /// 当前轮次中的消息。
    pub messages: Vec<ExternalMessage>,
}

/// 一条标准化消息。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalMessage {
    /// 外部平台消息 ID。外部平台拿不到时可以为 None。
    pub message_id: Option<String>,

    /// 消息角色：user 或 assistant。
    pub role: ExternalMessageRole,

    /// 消息正文。
    pub content: String,

    /// 消息时间戳，epoch milliseconds。
    ///
    /// 第一版如果拿不到真实消息时间，先使用导入时间。
    pub timestamp_ms: i64,
}

/// 外部消息角色。
///
/// `rename_all = "lowercase"` 会让 JSON 中输出 `user` / `assistant`。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExternalMessageRole {
    User,
    Assistant,
}

/// 记忆导入业务层错误。
///
/// 这里定义的是业务错误，再由 HTTP 层转换成统一 API error response。
#[derive(Debug, thiserror::Error)]
pub enum MemoryImportError {
    /// 请求参数不合法，例如 sources 为空。
    #[error("Invalid parameters. Required: sources")]
    InvalidParams,

    /// source_type 不在白名单里。
    #[error("Unsupported memory import source: {source_type}")]
    UnsupportedSource { source_type: String },

    /// 同一个 source_type 被重复传入。
    #[error("Duplicate memory import source: {source_type}")]
    DuplicateSource { source_type: String },

    /// 外部来源需要用户先登录。
    #[error("{source_type} login is required before importing memory")]
    SourceLoginRequired { source_type: String },

    /// 浏览器没有启动，或者 CDP 端口不可访问。
    #[error("Browser is not available for memory import: {message}")]
    BrowserUnavailable { message: String },

    /// Playwright 命令执行失败。
    #[error("Playwright failed during memory import: {message}")]
    PlaywrightFailed { message: String },

    /// source adapter 抓取或解析失败。
    #[error("Failed to collect memory from {source_type}: {message}")]
    SourceCollectFailed {
        source_type: String,
        message: String,
    },

    /// import_run 目录创建失败。
    #[error("Failed to create memory import run: {message}")]
    CreateFailed { message: String },

    /// 写 external_conversations.json / import_result.json / debug.log 失败。
    #[error("Failed to write memory import output: {message}")]
    StorageFailed { message: String },

    /// 写入 MemoryEngine / L0 失败。
    #[error("Failed to ingest imported memory into L0: {message}")]
    MemoryIngestFailed { message: String },

    /// TencentDB-Agent-Memory `/seed` 调用失败。
    #[error("Failed to seed imported memory into TencentDB-Agent-Memory: {message}")]
    TencentDbSeedFailed { message: String },
}

impl MemoryImportError {
    /// 对外 API 错误码。
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidParams => "INVALID_PARAMS",
            Self::UnsupportedSource { .. } => "UNSUPPORTED_SOURCE",
            Self::DuplicateSource { .. } => "DUPLICATE_SOURCE",
            Self::SourceLoginRequired { .. } => "SOURCE_LOGIN_REQUIRED",
            Self::BrowserUnavailable { .. } => "BROWSER_UNAVAILABLE",
            Self::PlaywrightFailed { .. } => "PLAYWRIGHT_FAILED",
            Self::SourceCollectFailed { .. } => "SOURCE_COLLECT_FAILED",
            Self::CreateFailed { .. } => "IMPORT_RUN_CREATE_FAILED",
            Self::StorageFailed { .. } => "IMPORT_OUTPUT_WRITE_FAILED",
            Self::MemoryIngestFailed { .. } => "MEMORY_INGEST_FAILED",
            Self::TencentDbSeedFailed { .. } => "TENCENTDB_SEED_FAILED",
        }
    }

    /// 对外错误提示。
    pub fn message(&self) -> String {
        self.to_string()
    }
}
