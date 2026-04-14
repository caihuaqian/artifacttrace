//! Trace 相关方法实现

use crate::ws::message::*;
use crate::config::get_workspace_root;
use artifacttrace_core::TraceEvent;
use artifacttrace_workspace::FileReader;
use artifacttrace_indexer::{ArtifactStore, RelationType};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// History 继承关系（单条边）
#[derive(Debug, Clone, serde::Serialize)]
pub struct HistoryEdge {
    /// 来源 Run ID
    pub from_run: String,
    /// 目标 Run ID
    pub to_run: String,
}

/// Run 的 History 关系集合（前驱和后继）
#[derive(Debug, Clone, serde::Serialize)]
pub struct HistoryRelations {
    /// 前驱边列表：predecessor -> run
    pub predecessors: Vec<HistoryEdge>,
    /// 后继边列表：run -> successor
    pub successors: Vec<HistoryEdge>,
}

/// Run 的 History 上下文
#[derive(Debug, Clone, serde::Serialize)]
pub struct RunHistoryContext {
    /// 前驱 Run（History Summary 来源）
    pub predecessor: Option<artifacttrace_indexer::RunRecord>,
    /// 后继 Run 列表（使用了该 Run 的 History）
    pub successors: Vec<artifacttrace_indexer::RunRecord>,
    /// 在 Task 中的位置（第几个 Run）
    pub position: usize,
    /// Task 下总 Run 数
    pub total_runs: usize,
}

/// 获取全局 ArtifactStore 单例
fn get_store() -> Result<Arc<Mutex<ArtifactStore>>, String> {
    let workspace_root = get_workspace_root();
    ArtifactStore::get_or_create(&workspace_root)
        .map_err(|e| format!("Failed to get artifact store: {}", e))
}

/// 获取 task 下的 .at/run 目录路径
fn get_task_at_run_dir(workspace_root: &PathBuf, task_id: &str) -> PathBuf {
    workspace_root.join("tasks").join(task_id).join(".at").join("run")
}

/// 查找 run 所属的 task_id
fn find_run_task_id(workspace_root: &PathBuf, run_id: &str) -> Option<String> {
    let tasks_dir = workspace_root.join("tasks");
    if !tasks_dir.exists() {
        return None;
    }

    if let Ok(entries) = std::fs::read_dir(&tasks_dir) {
        for entry in entries.flatten() {
            let task_dir = entry.path();
            if task_dir.is_dir() {
                let run_dir = task_dir.join(".at").join("run").join(run_id);
                if run_dir.exists() {
                    return Some(task_dir.file_name().unwrap().to_string_lossy().to_string());
                }
            }
        }
    }
    None
}

/// 处理 trace.xxx 方法
pub async fn handle_trace(msg: &ClientMessage) -> ServerMessage {
    match msg.msg_type.as_str() {
        MSG_TRACE_GET => handle_trace_get(msg),
        MSG_TRACE_GET_RELATIONS => handle_trace_get_relations(msg).await,
        _ => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::MethodNotFound.as_str(), "Unknown trace method"),
    }
}

/// trace.get - 获取 Trace 事件
fn handle_trace_get(msg: &ClientMessage) -> ServerMessage {
    let params: Result<TraceGetParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();

            // 查找 run 所属的 task
            let task_id = match find_run_task_id(&workspace_root, &p.run_id) {
                Some(tid) => tid,
                None => return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::RunNotFound, &format!("Run {} not found", p.run_id)),
            };

            let trace_file = get_task_at_run_dir(&workspace_root, &task_id).join(&p.run_id).join("trace.jsonl");

            if !trace_file.exists() {
                return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::RunNotFound, &format!("Run {} not found or trace.jsonl missing", p.run_id));
            }

            let reader = FileReader;
            match reader.read_jsonl::<TraceEvent>(&trace_file) {
                Ok(events) => {
                    let events_json: Vec<serde_json::Value> = events.iter()
                        .map(|e| serde_json::to_value(e).unwrap_or(serde_json::Value::Null))
                        .collect();

                    ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                        "run_id": p.run_id,
                        "events": events_json,
                        "count": events.len()
                    }))
                }
                Err(e) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::WorkspaceError, &format!("Failed to read trace.jsonl: {}", e)),
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters for trace.get"),
    }
}

/// trace.get_relations - 获取 data_id 的上下游关系 或 run_id 相关的数据
///
/// 模式1: 传入 data_id - 返回该数据被哪些 run 读取/写入/修改
/// 模式2: 传入 run_id - 返回该 run 相关的数据（文件、用户输入、模型输出等）
async fn handle_trace_get_relations(msg: &ClientMessage) -> ServerMessage {
    let params: Result<TraceGetRelationsParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            // 必须提供 data_id 或 run_id 之一
            if p.data_id.is_none() && p.run_id.is_none() {
                return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: data_id or run_id");
            }

            match get_store() {
                Ok(store_arc) => {
                    let store = store_arc.lock().unwrap();
                    // 模式2: 查询 run 相关的数据
                    if let Some(run_id) = &p.run_id {
                        tracing::info!("handle_trace_get_relations: run_id={}", run_id);

                        return match store.get_relations_by_run_id(run_id) {
                            Ok(relations) => {
                                // 分类为 produced (write/modify) 和 used (read)
                                let produced: Vec<&artifacttrace_indexer::RunFileRelation> = relations
                                    .iter()
                                    .filter(|r| r.relation_type == RelationType::Write
                                        || r.relation_type == RelationType::Modify)
                                    .collect();

                                let used: Vec<&artifacttrace_indexer::RunFileRelation> = relations
                                    .iter()
                                    .filter(|r| r.relation_type == RelationType::Read)
                                    .collect();

                                // 获取 run 信息
                                let run = store.get_run_by_id(run_id).ok().flatten();

                                // 计算 History 上下文：同 Task 下的前驱/后继 Run
                                let history_context = if let Some(ref run_record) = run {
                                    // 获取同 Task 下所有 Run，按时间排序
                                    let task_runs = store.get_runs_by_task_id(&run_record.task_id)
                                        .unwrap_or_default();

                                    let mut sorted_runs = task_runs;
                                    sorted_runs.sort_by(|a, b| {
                                        a.started_at.unwrap_or(0).cmp(&b.started_at.unwrap_or(0))
                                    });

                                    // 找到当前 Run 的位置
                                    let position = sorted_runs.iter()
                                        .position(|r| r.run_id == *run_id);

                                    if let Some(pos) = position {
                                        let predecessor = if pos > 0 {
                                            sorted_runs.get(pos - 1).cloned()
                                        } else {
                                            None
                                        };

                                        let successors: Vec<artifacttrace_indexer::RunRecord> = sorted_runs
                                            .iter()
                                            .skip(pos + 1)
                                            .cloned()
                                            .collect();

                                        Some(RunHistoryContext {
                                            predecessor,
                                            successors,
                                            position: pos + 1,  // 人类友好的计数（第几个）
                                            total_runs: sorted_runs.len(),
                                        })
                                    } else {
                                        None
                                    }
                                } else {
                                    None
                                };

                                ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                                    "run_id": run_id,
                                    "produced": produced.iter().map(|r| serde_json::json!({
                                        "run_id": r.run_id,
                                        "step_id": r.step_id,
                                        "task_id": r.task_id,
                                        "data_id": r.data_id,
                                        "data_type": r.data_type,
                                        "relation_type": r.relation_type.as_str()
                                    })).collect::<Vec<_>>(),
                                    "used": used.iter().map(|r| serde_json::json!({
                                        "run_id": r.run_id,
                                        "step_id": r.step_id,
                                        "task_id": r.task_id,
                                        "data_id": r.data_id,
                                        "data_type": r.data_type,
                                        "relation_type": r.relation_type.as_str()
                                    })).collect::<Vec<_>>(),
                                    "run": run,
                                    "history_context": history_context
                                }))
                            }
                            Err(e) => {
                                tracing::error!("handle_trace_get_relations: get_relations_by_run_id failed: {}", e);
                                ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e.to_string())
                            }
                        };
                    }

                    // 模式1: 查询 data_id 相关的 runs
                    let data_id = p.data_id.as_ref().unwrap();
                    tracing::info!("handle_trace_get_relations: data_id={}, task_id={:?}", data_id, p.task_id);

                    // 获取该数据的所有关系
                    let relations = store.get_relations_by_data_id(data_id, p.task_id.as_deref());

                    match relations {
                        Ok(relations) => {
                            // 分类为 produced_by (write/modify) 和 used_by (read)
                            let produced_by: Vec<&artifacttrace_indexer::RunFileRelation> = relations
                                .iter()
                                .filter(|r| r.relation_type == RelationType::Write
                                    || r.relation_type == RelationType::Modify)
                                .collect();

                            let used_by: Vec<&artifacttrace_indexer::RunFileRelation> = relations
                                .iter()
                                .filter(|r| r.relation_type == RelationType::Read)
                                .collect();

                            // 获取相关的 run 信息
                            let run_ids: std::collections::HashSet<String> = relations
                                .iter()
                                .map(|r| r.run_id.clone())
                                .collect();

                            let runs: Vec<artifacttrace_indexer::RunRecord> = run_ids
                                .iter()
                                .filter_map(|run_id| store.get_run_by_id(run_id).ok().flatten())
                                .collect();

                            // 计算 History 关系：获取每个 Run 的前驱和后继
                            let mut predecessors: Vec<HistoryEdge> = Vec::new();
                            let mut successors: Vec<HistoryEdge> = Vec::new();

                            for run in &runs {
                                // 获取前驱 Run（时间上紧邻的前一个）
                                if let Ok(Some(pred)) = store.get_run_predecessor(&run.run_id) {
                                    predecessors.push(HistoryEdge {
                                        from_run: pred.run_id.clone(),
                                        to_run: run.run_id.clone(),
                                    });
                                }

                                // 获取后继 Run（时间上紧邻的后一个）
                                if let Ok(Some(succ)) = store.get_run_successor(&run.run_id) {
                                    successors.push(HistoryEdge {
                                        from_run: run.run_id.clone(),
                                        to_run: succ.run_id.clone(),
                                    });
                                }
                            }

                            // 收集 history 关系涉及的额外 Run（不在当前 runs 列表中的）
                            let existing_run_ids: std::collections::HashSet<String> = runs
                                .iter()
                                .map(|r| r.run_id.clone())
                                .collect();

                            let history_run_ids: std::collections::HashSet<String> = predecessors
                                .iter()
                                .chain(successors.iter())
                                .flat_map(|e| [e.from_run.clone(), e.to_run.clone()])
                                .collect();

                            let additional_run_ids: Vec<String> = history_run_ids
                                .difference(&existing_run_ids)
                                .cloned()
                                .collect();

                            // 获取额外的 Run 信息（间接相关的 Run，只通过 History 关系关联）
                            let indirect_runs: Vec<artifacttrace_indexer::RunRecord> = additional_run_ids
                                .iter()
                                .filter_map(|run_id| store.get_run_by_id(run_id).ok().flatten())
                                .collect();

                            let history_relations = HistoryRelations {
                                predecessors,
                                successors,
                            };

                            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                                "data_id": data_id,
                                "produced_by": produced_by.iter().map(|r| serde_json::json!({
                                    "run_id": r.run_id,
                                    "step_id": r.step_id,
                                    "task_id": r.task_id,
                                    "data_id": r.data_id,
                                    "data_type": r.data_type,
                                    "relation_type": r.relation_type.as_str()
                                })).collect::<Vec<_>>(),
                                "used_by": used_by.iter().map(|r| serde_json::json!({
                                    "run_id": r.run_id,
                                    "step_id": r.step_id,
                                    "task_id": r.task_id,
                                    "data_id": r.data_id,
                                    "data_type": r.data_type,
                                    "relation_type": r.relation_type.as_str()
                                })).collect::<Vec<_>>(),
                                "runs": runs,
                                "indirect_runs": indirect_runs,
                                "history_relations": history_relations
                            }))
                        }
                        Err(e) => {
                            tracing::error!("handle_trace_get_relations: get_relations_by_data_id failed: {}", e);
                            ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e.to_string())
                        }
                    }
                }
                Err(e) => {
                    tracing::error!("handle_trace_get_relations: get_store failed: {}", e);
                    ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e)
                }
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}