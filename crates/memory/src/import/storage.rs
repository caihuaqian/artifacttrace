use std::path::{Path, PathBuf};

use serde::Serialize;

use super::types::{CreateImportRunPayload, ExternalConversationBatchFile, MemoryImportError};

/// 标准化外部对话文件名。
pub const EXTERNAL_CONVERSATIONS_FILE: &str = "external_conversations.json";

/// 返回给 API 调用方看的 output_file。
///
/// 这里刻意返回相对 workspace 的路径。这样用户换机器、换工作区时，
/// 响应内容仍然稳定，不会暴露本机绝对路径。
pub fn external_conversations_output_file(import_run_id: &str) -> String {
    format!(
        "memory/import_runs/{}/{}",
        import_run_id, EXTERNAL_CONVERSATIONS_FILE
    )
}

/// 创建某次导入运行的输出目录。
///
/// 第一版固定写到：
/// memory/import_runs/{import_run_id}/
pub fn create_import_run_dir(
    workspace_root: &Path,
    import_run_id: &str,
) -> Result<PathBuf, MemoryImportError> {
    let run_dir = workspace_root
        .join("memory")
        .join("import_runs")
        .join(import_run_id);

    std::fs::create_dir_all(&run_dir).map_err(|e| MemoryImportError::CreateFailed {
        message: e.to_string(),
    })?;

    Ok(run_dir)
}

/// 写入标准化后的外部对话文件。
///
/// 这是第一版最重要的验收产物。
pub fn write_external_conversations(
    run_dir: &Path,
    batch_file: &ExternalConversationBatchFile,
) -> Result<(), MemoryImportError> {
    write_pretty_json(&run_dir.join(EXTERNAL_CONVERSATIONS_FILE), batch_file)
}

/// 写入单个 batch 的标准化外部对话文件。
pub fn write_external_conversation_batch(
    run_dir: &Path,
    batch_index: usize,
    batch_file: &ExternalConversationBatchFile,
) -> Result<(), MemoryImportError> {
    let batch_dir = run_dir.join("batches");
    std::fs::create_dir_all(&batch_dir).map_err(|e| MemoryImportError::StorageFailed {
        message: e.to_string(),
    })?;

    write_pretty_json(
        &batch_dir.join(format!("batch_{:04}.json", batch_index)),
        batch_file,
    )
}

/// 写入本次导入运行的统计结果。
pub fn write_import_result(
    run_dir: &Path,
    payload: &CreateImportRunPayload,
) -> Result<(), MemoryImportError> {
    write_pretty_json(&run_dir.join("import_result.json"), payload)
}

/// 写入调试日志。
///
/// 第一版先写简单文本；后续接入 Playwright 后可以记录页面状态、
/// 登录判断结果、抓取数量和失败原因。
pub fn write_debug_log(run_dir: &Path, content: &str) -> Result<(), MemoryImportError> {
    std::fs::write(run_dir.join("debug.log"), content).map_err(|e| {
        MemoryImportError::StorageFailed {
            message: e.to_string(),
        }
    })
}

/// 以 pretty JSON 格式写文件。
///
/// 抽成小函数是为了让三个输出文件复用同一套错误处理。
fn write_pretty_json<T: Serialize>(path: &Path, value: &T) -> Result<(), MemoryImportError> {
    let content =
        serde_json::to_string_pretty(value).map_err(|e| MemoryImportError::StorageFailed {
            message: e.to_string(),
        })?;

    std::fs::write(path, content).map_err(|e| MemoryImportError::StorageFailed {
        message: e.to_string(),
    })
}
