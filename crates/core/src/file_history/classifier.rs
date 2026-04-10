//! File History Classifier — 有效性判断
//!
//! 在消费时（read_file 拦截）按需判断 history entries 的有效性。

use super::{FileHistoryEntry, FileOperation};

/// 标记哪些 entries 仍然 valid。
///
/// 两层检测：
/// 1. 外部修改检测：最后一条 entry 的 mtime ≠ 当前文件 mtime → 被外部改过 → 返回 true（应清空）
/// 2. 系统内修改检测：read 在最后一次 write 之前 → 失效
///
/// 返回 true 表示应清空该文件的所有 history（mtime 不一致）。
pub fn mark_validity(entries: &mut [FileHistoryEntry], current_mtime: Option<i64>) -> bool {
    if entries.is_empty() {
        return false;
    }

    // 第1层：外部修改检测
    if let Some(cur) = current_mtime {
        let last_known_mtime = entries.iter().rev().find_map(|e| e.file_mtime);
        if let Some(known) = last_known_mtime {
            if cur != known {
                return true; // 告诉调用方：清空这个文件的所有 history
            }
        }
    }

    // 第2层：系统内修改检测
    let last_write_ts = entries
        .iter()
        .filter(|e| matches!(e.operation, FileOperation::Write | FileOperation::Modify | FileOperation::Delete))
        .map(|e| e.timestamp)
        .max();

    for entry in entries.iter_mut() {
        if entry.operation == FileOperation::Read {
            entry.valid = match last_write_ts {
                Some(write_ts) => entry.timestamp > write_ts,
                None => true, // 从未被写过 → stable read
            };
        } else {
            // write/modify/delete operations are always valid
            entry.valid = true;
        }
    }

    false // 不需要清空
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn make_entry(op: FileOperation, secs_offset: i64, mtime: Option<i64>) -> FileHistoryEntry {
        FileHistoryEntry {
            run_id: "run-1".into(),
            agent_id: "agent-1".into(),
            timestamp: Utc::now() + chrono::Duration::seconds(secs_offset),
            file_path: "test.txt".into(),
            operation: op,
            summary: "test summary".into(),
            valid: true,
            model_used: "test-model".into(),
            file_mtime: mtime,
        }
    }

    #[test]
    fn test_stable_read() {
        let mut entries = vec![make_entry(FileOperation::Read, 0, Some(100))];
        let clear = mark_validity(&mut entries, Some(100));
        assert!(!clear);
        assert!(entries[0].valid);
    }

    #[test]
    fn test_read_before_write_invalid() {
        let mut entries = vec![
            make_entry(FileOperation::Read, 0, Some(100)),
            make_entry(FileOperation::Write, 1, Some(200)),
        ];
        let clear = mark_validity(&mut entries, Some(200));
        assert!(!clear);
        assert!(!entries[0].valid); // read before write → invalid
    }

    #[test]
    fn test_read_after_write_valid() {
        let mut entries = vec![
            make_entry(FileOperation::Write, 0, Some(100)),
            make_entry(FileOperation::Read, 1, Some(100)),
        ];
        let clear = mark_validity(&mut entries, Some(100));
        assert!(!clear);
        assert!(entries[1].valid); // read after write → valid
    }

    #[test]
    fn test_external_modification_clears() {
        let mut entries = vec![make_entry(FileOperation::Read, 0, Some(100))];
        let clear = mark_validity(&mut entries, Some(999)); // mtime changed
        assert!(clear); // should clear all history
    }

    #[test]
    fn test_no_mtime_no_clear() {
        let mut entries = vec![make_entry(FileOperation::Read, 0, None)];
        let clear = mark_validity(&mut entries, Some(100));
        assert!(!clear); // no known mtime → can't detect external change
        assert!(entries[0].valid);
    }

    #[test]
    fn test_multiple_writes_with_read_in_between() {
        let mut entries = vec![
            make_entry(FileOperation::Write, 0, Some(100)),
            make_entry(FileOperation::Read, 1, Some(100)),
            make_entry(FileOperation::Write, 2, Some(200)),
        ];
        let clear = mark_validity(&mut entries, Some(200));
        assert!(!clear);
        assert!(entries[0].valid); // write → always valid
        assert!(!entries[1].valid); // read before last write → invalid
        assert!(entries[2].valid); // write → always valid
    }

    #[test]
    fn test_modify_invalidates_read() {
        let mut entries = vec![
            make_entry(FileOperation::Read, 0, Some(100)),
            make_entry(FileOperation::Modify, 1, Some(200)),
        ];
        let clear = mark_validity(&mut entries, Some(200));
        assert!(!clear);
        assert!(!entries[0].valid); // read before modify → invalid
        assert!(entries[1].valid); // modify → always valid
    }

    #[test]
    fn test_delete_invalidates_read() {
        let mut entries = vec![
            make_entry(FileOperation::Read, 0, Some(100)),
            make_entry(FileOperation::Delete, 1, Some(100)),
        ];
        let clear = mark_validity(&mut entries, Some(100));
        assert!(!clear);
        assert!(!entries[0].valid); // read before delete → invalid
        assert!(entries[1].valid); // delete → always valid
    }

    #[test]
    fn test_empty_entries() {
        let mut entries: Vec<FileHistoryEntry> = vec![];
        let clear = mark_validity(&mut entries, None);
        assert!(!clear);
    }

    #[test]
    fn test_all_writes_no_reads() {
        let mut entries = vec![
            make_entry(FileOperation::Write, 0, Some(100)),
            make_entry(FileOperation::Modify, 1, Some(200)),
            make_entry(FileOperation::Write, 2, Some(300)),
        ];
        let clear = mark_validity(&mut entries, Some(300));
        assert!(!clear);
        assert!(entries[0].valid);
        assert!(entries[1].valid);
        assert!(entries[2].valid);
    }
}
