//! runs.estimate handler.
//!
//! Uses unified build_full_prompt for consistent token estimation.

use crate::config::get_workspace_root;
use crate::ws::message::*;
use crate::ws::methods::run::scheduler::{PromptTokenStats, build_full_prompt};

use super::super::utils;

/// runs.estimate - 估算输入 token 数量
///
/// 使用统一的 prompt 构建逻辑，确保估算结果与实际运行一致。
pub async fn handle_runs_estimate(msg: &ClientMessage) -> ServerMessage {
    #[derive(serde::Deserialize)]
    struct Params {
        task_id: String,
        agent_id: String,
        user_input: Option<String>,
        context: Option<crate::ws::message::RunStartContext>,
        history_mode: Option<String>,
    }

    let params: Result<Params, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();

            // 验证 agent
            let _agent = match utils::load_agent(&workspace_root, &p.agent_id) {
                Ok(a) => a,
                Err(e) => {
                    return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, &format!("Agent not found: {}", e));
                }
            };

            // 构建工作目录
            let working_dir = if utils::is_agent_mode(&p.task_id) {
                workspace_root.join("agents").join(&p.agent_id)
            } else {
                workspace_root.join("tasks").join(&p.task_id)
            };

            // 构建 RunsStartParams（用于 UI context）
            let request = RunsStartParams {
                task_id: Some(p.task_id.clone()),
                agent_id: Some(p.agent_id.clone()),
                mode: Some(if utils::is_agent_mode(&p.task_id) { "agent".to_string() } else { "task".to_string() }),
                history_mode: p.history_mode.clone(),
                context: p.context.clone(),
                inputs: p.user_input.as_ref().map(|input| serde_json::json!({ "prompt": input })),
                ..Default::default()
            };

            // 使用统一的 build_full_prompt
            let user_message = p.user_input.as_deref();
            let result = build_full_prompt(
                &workspace_root,
                &working_dir,
                &p.task_id,
                &p.agent_id,
                &request,
                user_message,
            ).await;

            let stats = result.token_stats;

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "identity_tokens": stats.identity_tokens,
                "history_summary_tokens": stats.history_summary_tokens,
                "recent_history_tokens": stats.recent_history_tokens,
                "task_context_tokens": stats.task_context_tokens,
                "environment_tokens": stats.environment_tokens,
                "working_set_tokens": stats.working_set_tokens,
                "user_question_tokens": stats.user_question_tokens,
                "total_tokens": stats.total_tokens,
                "layer_breakdown": {
                    "layer1_identity": stats.identity_tokens,
                    "layer2_history_summary": stats.history_summary_tokens,
                    "layer3_recent_history": stats.recent_history_tokens,
                    "layer4_task_context": stats.task_context_tokens,
                    "layer5_environment": stats.environment_tokens,
                    "layer6_working_set": stats.working_set_tokens,
                    "layer7_user_question": stats.user_question_tokens,
                },
                "has_history_summary": result.layer_history_summary.is_some(),
                "recent_messages_count": result.layer_recent_messages.len()
            }))
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: task_id, agent_id"),
    }
}