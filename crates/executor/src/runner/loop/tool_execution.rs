//! Tool execution for agentic loop (V2)
//!
//! V2: tool_execution.rs passes context only.
//! Tools internally decide execution mode and manage slots.

use std::sync::Arc;
use std::time::Duration;

use artifacttrace_llm::ToolCallRequest;

use super::types::{AgenticLoop, ToolCallResult};
use crate::runner::context::RunnerContext;
use crate::runner::tool::{ToolError, ToolOutput};
use crate::runner::blob_store::{CommitType, BlobInfo};

impl AgenticLoop {
    /// Execute tool calls with trace recording.
    pub(super) async fn execute_tool_calls_with_trace(
        &self,
        calls: &[ToolCallRequest],
        ctx: &RunnerContext,
        step_id: &str,
    ) -> Vec<ToolCallResult> {
        let mut results = Vec::new();

        for call in calls {
            if self.is_cancelled() {
                tracing::info!("Run cancelled, skipping remaining tool calls");
                results.push(ToolCallResult {
                    id: call.id.clone(),
                    name: call.name.clone(),
                    arguments: call.arguments.clone(),
                    result: Err(ToolError::Cancelled),
                    input_files: vec![],
                    output_files: vec![],
                    modified_files: vec![],
                    duration_ms: 0,
                });
                continue;
            }

            let result = self.execute_single_tool_with_trace(call, ctx, step_id).await;

            if matches!(&result.result, Err(ToolError::Cancelled)) {
                results.push(result);
                continue;
            }

            results.push(result);
        }

        results
    }

    /// Execute a single tool call with trace recording.
    async fn execute_single_tool_with_trace(
        &self,
        call: &ToolCallRequest,
        ctx: &RunnerContext,
        step_id: &str,
    ) -> ToolCallResult {
        let tool = self.tools.get(&call.name).await;

        // Check if tool exists and is allowed by permissions
        if let Some(t) = &tool {
            if !ctx.tool_permissions.is_tool_allowed(&call.name, t.source()) {
                tracing::warn!("Tool {} is not allowed by agent permissions", call.name);

                self.emit_event("tool_call_failed", &serde_json::json!({
                    "run_id": ctx.run_id,
                    "agent_id": ctx.agent_id,
                    "step_id": step_id,
                    "tool_call_id": call.id,
                    "tool_name": call.name,
                    "error": "Tool not allowed by agent permissions"
                }).to_string());

                return ToolCallResult {
                    id: call.id.clone(),
                    name: call.name.clone(),
                    arguments: call.arguments.clone(),
                    result: Err(ToolError::InvalidParameters(format!("Tool '{}' is not allowed by agent permissions", call.name))),
                    input_files: vec![],
                    output_files: vec![],
                    modified_files: vec![],
                    duration_ms: 0,
                };
            }
        }

        let (input_files, output_files, modified_files) = self.extract_file_refs(&call.name, &call.arguments);

        self.emit_event("tool_call_started", &serde_json::json!({
            "run_id": ctx.run_id,
            "agent_id": ctx.agent_id,
            "step_id": step_id,
            "tool_call_id": call.id,
            "tool_name": call.name,
            "arguments": call.arguments,
            "input_files": input_files
        }).to_string());

        let start = std::time::Instant::now();
        let execution_result = match tool {
            Some(ref tool) => {
                // V2: No pre-judgment of long-running. Tools decide internally.
                // Pass event_callback + tool_call_id, tools use if needed.
                let timeout_duration = tool.execution_timeout();
                let tool_clone = Arc::clone(tool);
                let args = call.arguments.clone();
                // Clone ctx and set event_callback + tool_call_id for tool execution
                let ctx_clone = ctx.clone()
                    .with_event_callback(self.event_callback.clone())
                    .with_tool_call_id(&call.id);

                let result = tokio::select! {
                    // Execute with panic protection and timeout
                    output = Self::execute_tool_safe(tool_clone, args, ctx_clone, timeout_duration) => {
                        output
                    }
                    _ = self.wait_for_cancel() => {
                        tool.cancel();

                        self.emit_event("tool_call_failed", &serde_json::json!({
                            "run_id": ctx.run_id,
                            "agent_id": ctx.agent_id,
                            "step_id": step_id,
                            "tool_call_id": call.id,
                            "tool_name": call.name,
                            "error": "Cancelled by user"
                        }).to_string());

                        return ToolCallResult {
                            id: call.id.clone(),
                            name: call.name.clone(),
                            arguments: call.arguments.clone(),
                            result: Err(ToolError::Cancelled),
                            input_files,
                            output_files,
                            modified_files,
                            duration_ms: start.elapsed().as_millis() as u64,
                        };
                    }
                };
                result
            }
            None => Err(ToolError::InvalidParameters(format!("Unknown tool: {}", call.name))),
        };

        let duration_ms = start.elapsed().as_millis() as u64;

        match &execution_result {
            Ok(output) => {
                // Commit version to BlobStore (if applicable)
                let blob_info = self.commit_tool_output(&call.name, &output.result, ctx).await;

                // Build result with blob info if available
                let result_json = if let Some(ref blob) = blob_info {
                    // Add blob_id + preview, truncate large content
                    let mut result_map = output.result.clone();
                    result_map["blob_id"] = serde_json::json!(blob.blob_id);
                    result_map["preview"] = serde_json::json!(blob.preview);
                    // Mark content as truncated if > 200 chars (Phase 3 会处理)
                    if let Some(content) = result_map.get("content") {
                        if let Some(content_str) = content.as_str() {
                            if content_str.len() > 200 {
                                result_map["content_truncated"] = serde_json::json!(true);
                            }
                        }
                    }
                    result_map
                } else {
                    output.result.clone()
                };

                self.emit_event("tool_call_completed", &serde_json::json!({
                    "run_id": ctx.run_id,
                    "agent_id": ctx.agent_id,
                    "step_id": step_id,
                    "tool_call_id": call.id,
                    "tool_name": call.name,
                    "result": result_json,
                    "input_files": input_files,
                    "output_files": output_files,
                    "modified_files": modified_files,
                    "duration_ms": duration_ms
                }).to_string());
            }
            Err(e) => {
                self.emit_event("tool_call_failed", &serde_json::json!({
                    "run_id": ctx.run_id,
                    "agent_id": ctx.agent_id,
                    "step_id": step_id,
                    "tool_call_id": call.id,
                    "tool_name": call.name,
                    "error": e.to_string()
                }).to_string());
            }
        }

        ToolCallResult {
            id: call.id.clone(),
            name: call.name.clone(),
            arguments: call.arguments.clone(),
            result: execution_result,
            input_files,
            output_files,
            modified_files,
            duration_ms,
        }
    }

    /// Execute a tool with panic protection and timeout.
    ///
    /// This wraps the tool execution in a tokio task to isolate panics,
    /// and applies a timeout to prevent hanging.
    async fn execute_tool_safe(
        tool: Arc<dyn crate::runner::Tool>,
        args: serde_json::Value,
        ctx: RunnerContext,
        timeout_duration: Duration,
    ) -> Result<ToolOutput, ToolError> {
        // Spawn a task to isolate the tool execution
        let handle = tokio::spawn(async move {
            tool.execute(args, &ctx).await
        });

        // Wait with timeout
        match tokio::time::timeout(timeout_duration, handle).await {
            Ok(Ok(result)) => result,  // Tool completed successfully
            Ok(Err(join_error)) => {
                // Task panicked or was cancelled
                if join_error.is_panic() {
                    let panic_msg = join_error.into_panic();
                    let panic_str = if let Some(s) = panic_msg.downcast_ref::<&str>() {
                        s.to_string()
                    } else if let Some(s) = panic_msg.downcast_ref::<String>() {
                        s.clone()
                    } else {
                        "Unknown panic".to_string()
                    };
                    tracing::error!("Tool execution panicked: {}", panic_str);
                    Err(ToolError::Panicked(panic_str))
                } else {
                    // Task was cancelled (shouldn't happen in normal operation)
                    Err(ToolError::Cancelled)
                }
            }
            Err(_) => {
                // Timeout
                tracing::warn!("Tool execution timed out after {:?}", timeout_duration);
                Err(ToolError::Timeout(timeout_duration))
            }
        }
    }

    /// Commit tool output to BlobStore.
    ///
    /// 根据 tool_name 判断是否需要 commit 版本：
    /// - read_file: 无版本则 commit baseline
    /// - write_file: 每次 commit 新版本
    /// - apply_patch: 每次 commit 新版本
    async fn commit_tool_output(
        &self,
        tool_name: &str,
        result: &serde_json::Value,
        ctx: &RunnerContext,
    ) -> Option<BlobInfo> {
        // 只处理需要版本追踪的 tool
        if !matches!(tool_name, "read_file" | "write_file" | "apply_patch" | "delete_file" | "move_file") {
            return None;
        }

        // BlobStore 必须存在（task mode）
        let store = ctx.blob_store.as_ref()?;

        // 处理 delete_file
        if tool_name == "delete_file" {
            let path_str = result.get("path").and_then(|p| p.as_str())?;
            let absolute_path = ctx.resolve_path(path_str);
            let relative_path = Self::get_relative_path(&absolute_path, ctx);

            // 只记录文件删除（不记录目录）
            let is_file = result.get("type").and_then(|t| t.as_str()) == Some("file");
            if !is_file {
                return None;
            }

            store.record_delete(&relative_path, &ctx.run_id, ctx.user_message.as_deref()).ok();
            tracing::info!("Recorded delete for {}", relative_path);
            return None;
        }

        // 处理 move_file
        if tool_name == "move_file" {
            let source_str = result.get("source").and_then(|s| s.as_str())?;
            let dest_str = result.get("destination").and_then(|d| d.as_str())?;

            let source_absolute = ctx.resolve_path(source_str);
            let dest_absolute = ctx.resolve_path(dest_str);
            let source_relative = Self::get_relative_path(&source_absolute, ctx);
            let dest_relative = Self::get_relative_path(&dest_absolute, ctx);

            // 源文件记录删除（如果是文件）
            if result.get("type").and_then(|t| t.as_str()) != Some("directory") {
                store.record_delete(&source_relative, &ctx.run_id, ctx.user_message.as_deref()).ok();
                tracing::info!("Recorded delete (move source) for {}", source_relative);
            }

            // 目标文件 commit 版本（如果存在且是文件）
            if dest_absolute.exists() && dest_absolute.is_file() {
                let content = tokio::fs::read(&dest_absolute).await.ok()?;
                // 如果目标文件没有历史，用 read (baseline)；否则用 patch
                let has_history = store.has_index(&dest_relative);
                let commit_type = if has_history { CommitType::Patch } else { CommitType::Read };

                let info = store.commit(
                    &dest_relative,
                    &content,
                    &ctx.run_id,
                    commit_type,
                    ctx.user_message.as_deref(),
                ).ok();

                if let Some(ref blob) = info {
                    tracing::info!(
                        "Committed version for {} (move dest): blob_id={}, size={}, commit_by={:?}",
                        dest_relative, blob.blob_id, blob.size, commit_type
                    );
                }
                return info;
            }
            return None;
        }

        // 处理 read_file, write_file, apply_patch
        // 从 result 获取文件路径
        let path_str = result.get("path")
            .and_then(|p| p.as_str())?;

        // 获取相对路径
        let absolute_path = ctx.resolve_path(path_str);
        let relative_path = Self::get_relative_path(&absolute_path, ctx);

        // 读取文件内容
        let content = tokio::fs::read(&absolute_path).await.ok()?;

        // 确定 commit 类型
        let commit_type = match tool_name {
            "read_file" => CommitType::Read,
            "write_file" => CommitType::Write,
            "apply_patch" => CommitType::Patch,
            _ => return None,
        };

        // Commit 版本（传入 user_message 作为 commit_message）
        tracing::info!(
            "[BlobStore] commit_via_tool_result: path={}, tool={}, user_message={:?}",
            relative_path, tool_name, ctx.user_message
        );

        let info = store.commit(
            &relative_path,
            &content,
            &ctx.run_id,
            commit_type,
            ctx.user_message.as_deref(),
        ).ok();

        if let Some(ref blob) = info {
            tracing::info!(
                "Committed version for {} via {}: blob_id={}, size={}",
                relative_path, tool_name, blob.blob_id, blob.size
            );
        }

        info
    }

    /// Get relative path from absolute path
    fn get_relative_path(absolute_path: &std::path::Path, ctx: &RunnerContext) -> String {
        // Try task_dir first
        if let Some(task_dir) = &ctx.task_dir {
            if let Ok(relative) = absolute_path.strip_prefix(task_dir) {
                return relative.to_string_lossy().to_string();
            }
        }

        // Try workspace_root
        if let Ok(relative) = absolute_path.strip_prefix(&ctx.workspace_root) {
            return relative.to_string_lossy().to_string();
        }

        // Fallback to absolute path
        absolute_path.to_string_lossy().to_string()
    }
}