//! Side effect handling for run registry

use artifacttrace_core::{DpmlDataRef, RefType, SideEffect, SideEffectType, TraceEvent, TraceEventType};
use tokio::sync::mpsc;
use super::types::{TaskMessage, TaskSubscriber};

/// 合并或添加 side effect
/// 对于同一文件路径，合并状态变化：
/// - created + modified = created
/// - modified + modified = modified
/// - created + deleted = 移除（不产生 side_effect）
/// - modified + deleted = deleted
pub fn merge_or_add_side_effect(side_effects: &mut Vec<SideEffect>, path: &str, change_type_str: &str) {
    let new_type = match change_type_str {
        "\"created\"" | "created" => SideEffectType::FileCreated,
        "\"deleted\"" | "deleted" => SideEffectType::FileDeleted,
        _ => SideEffectType::FileModified,
    };

    // 查找是否已有同一路径的 side_effect
    for i in 0..side_effects.len() {
        if side_effects[i].affected_data.data_id == path {
            let existing_type = side_effects[i].effect_type.clone();

            // 合并状态
            let merged_type = match (existing_type, new_type.clone()) {
                // created + modified = created
                (SideEffectType::FileCreated, SideEffectType::FileModified) => SideEffectType::FileCreated,
                // created + deleted = 移除
                (SideEffectType::FileCreated, SideEffectType::FileDeleted) => {
                    side_effects.remove(i);
                    return;
                }
                // modified + modified = modified
                (SideEffectType::FileModified, SideEffectType::FileModified) => SideEffectType::FileModified,
                // modified + deleted = deleted
                (SideEffectType::FileModified, SideEffectType::FileDeleted) => SideEffectType::FileDeleted,
                // deleted + * = 新状态（文件被删除后又有了操作）
                (SideEffectType::FileDeleted, _) => new_type,
                // 其他情况使用新状态
                _ => new_type,
            };

            // 更新已存在的 side_effect
            side_effects[i].effect_type = merged_type;
            return;
        }
    }

    // 没有找到同一路径，添加新的 side_effect
    side_effects.push(create_side_effect(path, change_type_str));
}

/// 创建 SideEffect
pub fn create_side_effect(path: &str, change_type_str: &str) -> SideEffect {
    let effect_type = match change_type_str {
        "\"created\"" | "created" => SideEffectType::FileCreated,
        "\"deleted\"" | "deleted" => SideEffectType::FileDeleted,
        _ => SideEffectType::FileModified,
    };

    SideEffect {
        effect_type,
        affected_data: DpmlDataRef::file(path, RefType::Write),
        description: None,
    }
}

/// 清理 LLM 输出中的 agent 前缀
/// LLM 可能模仿历史消息格式 "[agentId]: xxx"，需要去掉这个前缀
pub fn strip_agent_prefix(content: &str) -> String {
    // 匹配 [xxx]: 或 (xxx): 格式的前缀
    // 注意：agentId 可能包含空格、中文、英文等字符，但不包含 ] 或 )
    if let Some(rest) = content.strip_prefix('[') {
        // 查找对应的 ]
        if let Some(close_pos) = rest.find("]:") {
            let after_prefix = &rest[close_pos + 2..];
            // 去掉可能的前导空格
            return after_prefix.trim_start().to_string();
        }
    }
    if let Some(rest) = content.strip_prefix('(') {
        // 查找对应的 ):
        if let Some(close_pos) = rest.find("):") {
            let after_prefix = &rest[close_pos + 2..];
            // 去掉可能的前导空格
            return after_prefix.trim_start().to_string();
        }
    }
    // 没有前缀，原样返回
    content.to_string()
}

/// 广播文件变化事件给订阅者
pub async fn broadcast_file_change(
    task_subscribers: &std::collections::HashMap<String, Vec<TaskSubscriber>>,
    task_id: &str,
    path: &str,
    change_type_str: &str,
) {
    if let Some(subs) = task_subscribers.get(task_id) {
        let trace_event = TraceEvent::file_changed(task_id, path, change_type_str);
        for sub in subs {
            let _ = sub.event_tx.try_send(TaskMessage::TraceEvent(trace_event.clone()));
        }
    }
}