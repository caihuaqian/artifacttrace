//! Compact IO operations: loading summaries, run management, saving

use super::super::{HistoryManager, HistorySummary, RunInfo};

/// 检查可 compact 的 run 数量（用于前端提示）
pub fn get_runs_to_compact_count(
    history_manager: &HistoryManager,
    task_id: &str,
    keep_recent: usize,
) -> usize {
    // 1. 获取上一个 summary 的 last_run_id
    let previous_summary = load_latest_summary_blocking(history_manager, task_id);
    let start_run_id = previous_summary
        .as_ref()
        .map(|s| s.compact_range.last_run_id.clone());

    // 2. 计算可 compact 的 run 数量
    match get_runs_to_compact(history_manager, task_id, start_run_id.as_deref(), keep_recent) {
        Ok(runs) => runs.len(),
        Err(_) => 0,
    }
}

/// 加载最新的 HistorySummary（阻塞版本）
pub fn load_latest_summary_blocking(
    history_manager: &HistoryManager,
    task_id: &str,
) -> Option<HistorySummary> {
    let history_dir = history_manager.get_history_dir(task_id);

    if !history_dir.exists() {
        return None;
    }

    let mut files: Vec<String> = std::fs::read_dir(&history_dir)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            name.starts_with("hs_") && name.ends_with(".json")
        })
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();

    if files.is_empty() {
        return None;
    }

    files.sort();
    files.reverse();

    let latest_file = history_dir.join(&files[0]);
    let content = std::fs::read_to_string(&latest_file).ok()?;
    serde_json::from_str(&content).ok()
}

/// 加载最新的 HistorySummary（异步版本）
pub async fn load_latest_summary(
    history_manager: &HistoryManager,
    task_id: &str,
) -> Result<Option<HistorySummary>, String> {
    let history_dir = history_manager.get_history_dir(task_id);

    if !history_dir.exists() {
        return Ok(None);
    }

    let mut files: Vec<String> = std::fs::read_dir(&history_dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            name.starts_with("hs_") && name.ends_with(".json")
        })
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();

    if files.is_empty() {
        return Ok(None);
    }

    files.sort();
    files.reverse();

    let latest_file = history_dir.join(&files[0]);
    let content = std::fs::read_to_string(&latest_file).map_err(|e| e.to_string())?;
    let summary: HistorySummary = serde_json::from_str(&content).map_err(|e| e.to_string())?;

    Ok(Some(summary))
}

/// 获取要 compact 的 run 列表
pub fn get_runs_to_compact(
    history_manager: &HistoryManager,
    task_id: &str,
    start_after_run_id: Option<&str>,
    keep_recent: usize,
) -> Result<Vec<RunInfo>, String> {
    let at_run_dir = history_manager
        .workspace_root
        .join("tasks")
        .join(task_id)
        .join(".at")
        .join("run");

    if !at_run_dir.exists() {
        return Ok(Vec::new());
    }

    // 列出所有 run 目录
    let mut run_dirs: Vec<RunInfo> = std::fs::read_dir(&at_run_dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            name.starts_with("run_")
        })
        .filter_map(|e| {
            let run_id = e.file_name().to_string_lossy().to_string();
            let run_dir = e.path();
            let created_at = run_dir.metadata().ok()?.created().ok();
            Some(RunInfo {
                run_id,
                run_dir,
                created_at,
            })
        })
        .collect();

    // 按创建时间排序（旧的在前）
    run_dirs.sort_by(|a, b| {
        let a_time = a.created_at.unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        let b_time = b.created_at.unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        a_time.cmp(&b_time)
    });

    // 找到 start_after_run_id 的位置
    let start_index = match start_after_run_id {
        Some(run_id) => run_dirs
            .iter()
            .position(|r| &r.run_id == run_id)
            .map(|pos| pos + 1)
            .unwrap_or(0),
        None => 0,
    };

    // 排除最近 keep_recent 个 run
    let effective_keep = keep_recent;
    let total_runs = run_dirs.len();
    let end_index = if total_runs > effective_keep {
        total_runs - effective_keep
    } else {
        return Ok(Vec::new()); // 没有足够的 run 可以 compact
    };

    let runs_to_compact: Vec<RunInfo> = run_dirs
        .into_iter()
        .skip(start_index)
        .take(end_index - start_index)
        .collect();

    Ok(runs_to_compact)
}

/// 保存 HistorySummary 到文件
pub async fn save_summary(
    history_manager: &HistoryManager,
    task_id: &str,
    summary: &HistorySummary,
) -> Result<(), String> {
    let history_dir = history_manager.get_history_dir(task_id);

    // 创建目录
    std::fs::create_dir_all(&history_dir).map_err(|e| e.to_string())?;

    // 写入文件
    let file_path = history_dir.join(format!("{}.json", summary.id));
    let json = serde_json::to_string_pretty(summary).map_err(|e| e.to_string())?;
    std::fs::write(&file_path, json).map_err(|e| e.to_string())?;

    tracing::info!("Saved history summary to {:?}", file_path);

    Ok(())
}