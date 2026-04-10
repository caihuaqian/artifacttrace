//! File History Storage — per-agent, per-file JSONL 存储
//!
//! 存储位置: tasks/{task_id}/.at/file_history/{agent_id}/{hash}.jsonl

use std::path::{Path, PathBuf};
use std::io::{BufRead, Write};

use super::FileHistoryEntry;

/// 每个文件最多保留的 history 条数
const MAX_ENTRIES_PER_FILE: usize = 50;

/// 将文件路径转为安全的文件名（确定性字符替换，无哈希冲突）
pub fn normalize_path(file_path: &str) -> String {
    let encoded = file_path
        .replace('/', "_S_")
        .replace('\\', "_B_")
        .replace('.', "_D_")
        .replace(' ', "_W_");
    if encoded.len() > 200 {
        // Truncate and append a simple deterministic hash suffix to avoid collisions
        let hash: u64 = file_path.bytes().fold(0u64, |acc, b| {
            acc.wrapping_mul(31).wrapping_add(b as u64)
        });
        format!("{}_{:016x}", &encoded[..180], hash)
    } else {
        encoded
    }
}

/// 获取某 Agent 某文件的 JSONL 路径
fn get_entry_path(workspace_root: &Path, task_id: &str, agent_id: &str, file_path: &str) -> PathBuf {
    workspace_root
        .join("tasks")
        .join(task_id)
        .join(".at")
        .join("file_history")
        .join(agent_id)
        .join(format!("{}.jsonl", normalize_path(file_path)))
}

/// 获取 file_history 根目录
fn get_history_root(workspace_root: &Path, task_id: &str) -> PathBuf {
    workspace_root
        .join("tasks")
        .join(task_id)
        .join(".at")
        .join("file_history")
}

/// Append 一条记录到某 Agent 某文件的 JSONL。
/// 超过 MAX_ENTRIES_PER_FILE 条时，保留最近的条目并重写。
pub fn append_entry(
    workspace_root: &Path,
    task_id: &str,
    agent_id: &str,
    file_path: &str,
    entry: &FileHistoryEntry,
) {
    let path = get_entry_path(workspace_root, task_id, agent_id, file_path);

    // 确保目录存在
    if let Some(parent) = path.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            eprintln!("[artifacttrace] failed to create directory {:?}: {}", parent, e);
            return;
        }
    }

    // Always read existing entries, append new one, and atomically rewrite.
    // This avoids TOCTOU race conditions and partial writes.
    let mut entries = load_entries_from_file(&path);
    entries.push(entry.clone());

    // Truncate to MAX_ENTRIES_PER_FILE if needed (keep most recent)
    if entries.len() > MAX_ENTRIES_PER_FILE {
        let keep_from = entries.len() - MAX_ENTRIES_PER_FILE;
        entries = entries.split_off(keep_from);
    }

    // Atomic write: write to temp file, then rename
    let tmp_path = path.with_extension("jsonl.tmp");
    write_entries_to_file(&tmp_path, &entries);
    if let Err(e) = std::fs::rename(&tmp_path, &path) {
        eprintln!("[artifacttrace] failed to rename {:?} -> {:?}: {}", tmp_path, path, e);
    }
}

/// 读取某 Agent 对某文件的全部历史
pub fn load_file_history(
    workspace_root: &Path,
    task_id: &str,
    agent_id: &str,
    file_path: &str,
) -> Vec<FileHistoryEntry> {
    let path = get_entry_path(workspace_root, task_id, agent_id, file_path);
    load_entries_from_file(&path)
}

/// 读取某 Agent 的全部文件历史（用于 callagent 注入）
pub fn load_all_file_histories(
    workspace_root: &Path,
    task_id: &str,
    agent_id: &str,
) -> Vec<(String, Vec<FileHistoryEntry>)> {
    let agent_dir = get_history_root(workspace_root, task_id).join(agent_id);
    if !agent_dir.exists() {
        return Vec::new();
    }

    let mut result = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&agent_dir) {
        for entry in entries.flatten() {
            if entry.path().extension().map_or(false, |ext| ext == "jsonl") {
                let mut file_entries = load_entries_from_file(&entry.path());
                if !file_entries.is_empty() {
                    let file_path = file_entries[0].file_path.clone();
                    // Mark validity so delegate injection only includes valid entries
                    super::classifier::mark_validity(&mut file_entries, None);
                    result.push((file_path, file_entries));
                }
            }
        }
    }

    result
}

/// 跨所有 Agent 加载某文件的历史，按 timestamp 排序
pub fn load_any_agent_file_history(
    workspace_root: &Path,
    task_id: &str,
    file_path: &str,
) -> Vec<FileHistoryEntry> {
    let history_root = get_history_root(workspace_root, task_id);
    if !history_root.exists() {
        return Vec::new();
    }

    let hash = normalize_path(file_path);
    let filename = format!("{}.jsonl", hash);
    let mut all_entries = Vec::new();

    // 扫描所有 agent 子目录
    if let Ok(agents) = std::fs::read_dir(&history_root) {
        for agent_entry in agents.flatten() {
            if agent_entry.path().is_dir() {
                let jsonl_path = agent_entry.path().join(&filename);
                if jsonl_path.exists() {
                    all_entries.extend(load_entries_from_file(&jsonl_path));
                }
            }
        }
    }

    // 按 timestamp 排序
    all_entries.sort_by_key(|e| e.timestamp);
    all_entries
}

/// 清空某文件在所有 Agent 下的 history（mtime 不一致时调用）
pub fn clear_file_history(workspace_root: &Path, task_id: &str, file_path: &str) {
    let history_root = get_history_root(workspace_root, task_id);
    if !history_root.exists() {
        return;
    }

    let hash = normalize_path(file_path);
    let filename = format!("{}.jsonl", hash);

    if let Ok(agents) = std::fs::read_dir(&history_root) {
        for agent_entry in agents.flatten() {
            if agent_entry.path().is_dir() {
                let jsonl_path = agent_entry.path().join(&filename);
                if jsonl_path.exists() {
                    let _ = std::fs::remove_file(&jsonl_path);
                }
            }
        }
    }
}

/// 将某 Agent 的文件历史格式化为可注入 prompt 的文本
pub fn format_agent_summary(agent_id: &str, histories: &[(String, Vec<FileHistoryEntry>)]) -> String {
    let mut text = format!("# Handoff from parent agent (\"{}\")\n\n", agent_id);
    text.push_str("The parent agent performed the following file operations:\n\n");

    for (file_path, entries) in histories {
        // 只展示最近 3 条 valid 的
        let valid: Vec<_> = entries.iter().filter(|e| e.valid).rev().take(3).collect();
        for entry in valid.iter().rev() {
            text.push_str(&format!(
                "- {} `{}`: {}\n",
                entry.operation.display_name(),
                file_path,
                entry.summary
            ));
        }
    }

    text.push_str("\nNote: When you read these files, detailed history will be provided automatically.\n");
    text
}

// ========== 内部工具函数 ==========

fn load_entries_from_file(path: &Path) -> Vec<FileHistoryEntry> {
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return Vec::new(),
    };

    std::io::BufReader::new(file)
        .lines()
        .flatten()
        .filter(|l| !l.is_empty())
        .filter_map(|l| {
            serde_json::from_str::<FileHistoryEntry>(&l).map_err(|e| {
                eprintln!("[artifacttrace] failed to parse JSON line in {:?}: {}", path, e);
                e
            }).ok()
        })
        .collect()
}

fn write_entries_to_file(path: &Path, entries: &[FileHistoryEntry]) {
    let mut file = match std::fs::File::create(path) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("[artifacttrace] failed to create file {:?}: {}", path, e);
            return;
        }
    };
    for entry in entries {
        match serde_json::to_string(entry) {
            Ok(line) => {
                if let Err(e) = writeln!(file, "{}", line) {
                    eprintln!("[artifacttrace] failed to write to {:?}: {}", path, e);
                }
            }
            Err(e) => {
                eprintln!("[artifacttrace] failed to serialize entry: {}", e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_history::{FileHistoryEntry, FileOperation};
    use chrono::{Duration, Utc};
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn tmp_workspace() -> PathBuf {
        let id = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir()
            .join("artifacttrace_test")
            .join(format!("{}_{}", std::process::id(), id));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_entry(agent_id: &str, file_path: &str, summary: &str, ts: chrono::DateTime<Utc>) -> FileHistoryEntry {
        FileHistoryEntry {
            run_id: "run-1".into(),
            agent_id: agent_id.into(),
            timestamp: ts,
            file_path: file_path.into(),
            operation: FileOperation::Read,
            summary: summary.into(),
            valid: true,
            model_used: "test".into(),
            file_mtime: None,
        }
    }

    // --- 1. normalize_path ---

    #[test]
    fn test_normalize_path_basic() {
        assert_eq!(normalize_path("src/main.rs"), "src_S_main_D_rs");
        assert_eq!(normalize_path("README.md"), "README_D_md");
    }

    #[test]
    fn test_normalize_path_spaces() {
        assert_eq!(normalize_path("my file.rs"), "my_W_file_D_rs");
    }

    #[test]
    fn test_normalize_path_long() {
        let long = "a/".repeat(150); // 300 chars
        let result = normalize_path(&long);
        assert!(result.len() <= 200, "long path should be truncated");
        assert!(result.contains("_"), "should contain hash suffix");
    }

    // --- 2. append_entry + load_file_history ---

    #[test]
    fn test_append_and_load() {
        let ws = tmp_workspace();
        let entry = make_entry("agent-1", "src/lib.rs", "read the file", Utc::now());
        append_entry(&ws, "task-1", "agent-1", "src/lib.rs", &entry);

        let loaded = load_file_history(&ws, "task-1", "agent-1", "src/lib.rs");
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].summary, "read the file");
        assert_eq!(loaded[0].agent_id, "agent-1");
        assert_eq!(loaded[0].file_path, "src/lib.rs");
    }

    // --- 3. 50-entry cap ---

    #[test]
    fn test_max_entries_cap() {
        let ws = tmp_workspace();
        let base_ts = Utc::now();
        for i in 0..55 {
            let entry = make_entry("a", "f.rs", &format!("s{}", i), base_ts + Duration::seconds(i));
            append_entry(&ws, "t", "a", "f.rs", &entry);
        }
        let loaded = load_file_history(&ws, "t", "a", "f.rs");
        assert_eq!(loaded.len(), MAX_ENTRIES_PER_FILE);
        // Should keep the most recent 50 (indices 5..55)
        assert_eq!(loaded[0].summary, "s5");
        assert_eq!(loaded[49].summary, "s54");
    }

    // --- 4. load_any_agent_file_history ---

    #[test]
    fn test_load_any_agent_file_history() {
        let ws = tmp_workspace();
        let t0 = Utc::now();
        let e1 = make_entry("agent-a", "shared.rs", "a-read", t0);
        let e2 = make_entry("agent-b", "shared.rs", "b-read", t0 + Duration::seconds(1));
        let e3 = make_entry("agent-a", "shared.rs", "a-write", t0 + Duration::seconds(2));

        append_entry(&ws, "t", "agent-a", "shared.rs", &e1);
        append_entry(&ws, "t", "agent-b", "shared.rs", &e2);
        append_entry(&ws, "t", "agent-a", "shared.rs", &e3);

        let all = load_any_agent_file_history(&ws, "t", "shared.rs");
        assert_eq!(all.len(), 3);
        // Should be sorted by timestamp
        assert_eq!(all[0].summary, "a-read");
        assert_eq!(all[1].summary, "b-read");
        assert_eq!(all[2].summary, "a-write");
    }

    // --- 5. clear_file_history ---

    #[test]
    fn test_clear_file_history() {
        let ws = tmp_workspace();
        let ts = Utc::now();
        append_entry(&ws, "t", "a1", "x.rs", &make_entry("a1", "x.rs", "s1", ts));
        append_entry(&ws, "t", "a2", "x.rs", &make_entry("a2", "x.rs", "s2", ts));

        // Both agents have entries
        assert_eq!(load_file_history(&ws, "t", "a1", "x.rs").len(), 1);
        assert_eq!(load_file_history(&ws, "t", "a2", "x.rs").len(), 1);

        clear_file_history(&ws, "t", "x.rs");

        assert!(load_file_history(&ws, "t", "a1", "x.rs").is_empty());
        assert!(load_file_history(&ws, "t", "a2", "x.rs").is_empty());
    }

    // --- 6. format_agent_summary ---

    #[test]
    fn test_format_agent_summary() {
        let ts = Utc::now();
        let entries = vec![
            make_entry("p", "src/main.rs", "initialized project", ts),
            make_entry("p", "src/lib.rs", "added helpers", ts),
        ];
        let histories = vec![
            ("src/main.rs".to_string(), vec![entries[0].clone()]),
            ("src/lib.rs".to_string(), vec![entries[1].clone()]),
        ];

        let output = format_agent_summary("parent-agent", &histories);
        assert!(output.contains("parent-agent"));
        assert!(output.contains("src/main.rs"));
        assert!(output.contains("src/lib.rs"));
        assert!(output.contains("initialized project"));
        assert!(output.contains("added helpers"));
    }
}
