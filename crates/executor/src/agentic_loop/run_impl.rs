//! Agentic loop run methods implementation.

use artifacttrace_core::DpmlDataRef;
use artifacttrace_llm::{ChatMessage, LlmResponseContent};

use super::types::{AgenticLoop, LoopExecutionSummary, ToolStep};
use super::utils::persist_or_inline_tool_result;
use crate::context::RunnerContext;

impl AgenticLoop {
    /// Run the agentic loop with pre-built messages (5-layer architecture).
    ///
    /// This is the primary entry point for the new 5-layer prompt architecture.
    /// Messages should be built using `PromptBuilder.build_all_layers()`.
    ///
    /// The messages should include all 5 layers:
    /// - Layer 1: Identity (AGENTS.md + TOOLS.md) - system message
    /// - Layer 2: History Summary - system message (optional)
    /// - Layer 3: Recent History - assistant/user messages
    /// - Layer 4: Current Environment - system message
    /// - Layer 5: User's Question - user message
    ///
    /// # Arguments
    /// * `messages` - Pre-built messages array (Layer 1-5 from PromptBuilder)
    /// * `ctx` - Runner context with task/agent info
    pub async fn run_with_messages(
        &self,
        messages: Vec<ChatMessage>,
        ctx: &RunnerContext,
    ) -> Result<LoopExecutionSummary, crate::error::ExecutorError> {
        let result = self.run_with_messages_inner(messages, ctx).await;
        self.clear_file_memory_run(ctx).await;
        result
    }

    async fn run_with_messages_inner(
        &self,
        messages: Vec<ChatMessage>,
        ctx: &RunnerContext,
    ) -> Result<LoopExecutionSummary, crate::error::ExecutorError> {
        let mut messages = messages;
        let mut tool_steps: Vec<ToolStep> = Vec::new();
        let mut total_input_tokens: u64 = 0;
        let mut total_output_tokens: u64 = 0;
        let mut available_inputs: Vec<DpmlDataRef> = Vec::new();

        // Extract user message for input reference
        let user_message: String = messages
            .last()
            .and_then(|m| m.content.as_ref())
            .map(|c| c.chars().take(self.config.max_content_trunc).collect())
            .unwrap_or_default();

        for iteration in 1..=self.config.max_iterations {
            let step_id = format!("step_{}", iteration);
            tracing::info!("=== Loop Iteration {} ===", iteration);

            tracing::info!(
                "[ITERATION-START] Checking cancelled flag before iteration {}",
                iteration
            );
            if self.is_cancelled() {
                tracing::info!("[ITERATION-START] Run cancelled at start of iteration {}, emitting run_cancelled event", iteration);
                self.emit_event(
                    "run_cancelled",
                    &serde_json::json!({
                        "run_id": ctx.run_id,
                        "agent_id": ctx.agent_id,
                        "step_id": step_id,
                        "iteration": iteration
                    })
                    .to_string(),
                );

                return Ok(LoopExecutionSummary::stopped(tool_steps, iteration)
                    .with_tokens(total_input_tokens, total_output_tokens));
            }

            let tool_defs = self.tools.filtered_definitions(&ctx.tool_permissions).await;
            tracing::info!("ModelCall: {} tools available", tool_defs.len());

            let model_call_id = format!("model_{}", iteration);
            let mut model_inputs: Vec<DpmlDataRef> = available_inputs.clone();

            // Add input reference based on run_mode (caller info)
            let input_ref = match ctx.run_mode.as_deref() {
                Some("delegate") | Some("return") => {
                    // Agent call from another agent via call_agent
                    DpmlDataRef::agent_request(&ctx.run_id, ctx.caller_agent_id.as_deref())
                        .with_content(&user_message, self.config.max_content_trunc)
                }
                _ => {
                    // Direct user input
                    DpmlDataRef::user_input(&ctx.run_id)
                        .with_content(&user_message, self.config.max_content_trunc)
                }
            };
            model_inputs.push(input_ref);

            self.emit_event("model_call_started", &serde_json::json!({
                "run_id": ctx.run_id,
                "agent_id": ctx.agent_id,
                "step_id": step_id,
                "model_call_id": model_call_id,
                "model_name": self.llm.model_name(),
                "inputs": model_inputs.iter().map(|i| {
                    let mut json = serde_json::json!({
                        "data_type": i.data_type,
                        "data_id": i.data_id,
                        "ref_type": i.ref_type
                    });
                    if let Some(ref content) = i.content {
                        json["content"] = serde_json::Value::String(content.clone());
                    }
                    if let Some(ref snapshot) = i.snapshot {
                        json["snapshot"] = serde_json::Value::String(snapshot.clone());
                    }
                    if let Some(size) = i.size {
                        json["size"] = serde_json::Value::Number(size.into());
                    }
                    // Add caller_agent_id for agent_request type inputs
                    if i.data_type == artifacttrace_core::DataType::AgentRequest {
                        if let Some(ref caller_id) = ctx.caller_agent_id {
                            json["caller_agent_id"] = serde_json::Value::String(caller_id.clone());
                        }
                    }
                    json
                }).collect::<Vec<_>>()
            }).to_string());

            tracing::info!("Calling LLM...");
            let llm_start = std::time::Instant::now();

            let response = self
                .call_llm_streaming(&messages, &tool_defs, &step_id, &model_call_id, ctx)
                .await?;

            let llm_duration_ms = llm_start.elapsed().as_millis() as u64;
            let token_usage_json = response
                .token_usage
                .as_ref()
                .and_then(|usage| serde_json::to_value(usage).ok());

            if let Some(ref usage) = response.token_usage {
                total_input_tokens += usage.input as u64;
                total_output_tokens += usage.output as u64;
            }

            match response.content {
                LlmResponseContent::Text(text) => {
                    tracing::info!("=== LLM Response (Text) ===");
                    tracing::info!("Content length: {} chars", text.chars().count());

                    self.emit_event(
                        "model_call_completed",
                        &serde_json::json!({
                            "run_id": ctx.run_id,
                            "agent_id": ctx.agent_id,
                            "step_id": step_id,
                            "model_call_id": model_call_id,
                            "model_name": self.llm.model_name(),
                            "content": text,
                            "response_type": "text",
                            "duration_ms": llm_duration_ms,
                            "token_usage": token_usage_json
                        })
                        .to_string(),
                    );
                    self.record_file_memory_observation(&text, ctx).await;

                    tracing::info!("[RUN_IMPL] Text response, returning LoopExecutionSummary::response for run {}", ctx.run_id);
                    return Ok(LoopExecutionSummary::response(text, tool_steps, iteration)
                        .with_tokens(total_input_tokens, total_output_tokens));
                }
                LlmResponseContent::ToolCalls { calls, content } => {
                    tracing::info!("=== LLM Response (Tool Calls) ===");
                    tracing::info!("Tool calls count: {}", calls.len());

                    self.emit_event("model_call_completed", &serde_json::json!({
                        "run_id": ctx.run_id,
                        "agent_id": ctx.agent_id,
                        "step_id": step_id,
                        "model_call_id": model_call_id,
                        "model_name": self.llm.model_name(),
                        "content": content,
                        "response_type": "tool_calls",
                        "tool_calls": calls.iter().map(|c| serde_json::json!({"id": c.id, "name": c.name, "arguments": c.arguments})).collect::<Vec<_>>(),
                        "duration_ms": llm_duration_ms,
                        "token_usage": token_usage_json
                    }).to_string());

                    if let Some(observation) = content.as_deref() {
                        self.record_file_memory_observation(observation, ctx).await;
                    }
                    messages.push(ChatMessage::assistant_with_tool_calls(
                        content.as_deref().unwrap_or(""),
                        calls.clone(),
                    ));

                    tracing::info!("Executing tool calls...");
                    let results = self
                        .execute_tool_calls_with_trace(&calls, ctx, &step_id)
                        .await;

                    available_inputs.clear();

                    for result in &results {
                        let content = match &result.result {
                            Ok(output) => serde_json::to_string(&output.result)
                                .unwrap_or_else(|_| output.result.to_string()),
                            Err(e) => format!("Error: {}", e),
                        };

                        // Persist-to-disk for large tool results (Claude Code pattern)
                        let content_for_messages = persist_or_inline_tool_result(
                            &content,
                            &result.id,
                            ctx.run_dir.as_ref(),
                            self.config.tool_result_warn_threshold,
                            self.config.tool_result_persist_threshold,
                        );
                        messages.push(ChatMessage::tool_result(
                            &result.id,
                            &result.name,
                            content_for_messages,
                        ));

                        tool_steps.push(ToolStep::new(
                            result.id.clone(),
                            result.name.clone(),
                            result.arguments.clone(),
                            content.clone(),
                        ));

                        available_inputs.push(
                            DpmlDataRef::tool_output(&result.id)
                                .with_content(&content, self.config.max_content_trunc),
                        );

                        for file in &result.input_files {
                            available_inputs.push(DpmlDataRef::file_read(file));
                        }
                    }
                }
            }

            tracing::info!("=== Iteration {} Complete ===", iteration);
        }

        Ok(
            LoopExecutionSummary::max_iterations(tool_steps, self.config.max_iterations)
                .with_tokens(total_input_tokens, total_output_tokens),
        )
    }

    /// Run the agentic loop with history messages (legacy API).
    ///
    /// This method builds messages internally using the old single-system-prompt approach.
    /// For new code, prefer `run_with_messages()` with `PromptBuilder.build_all_layers()`.
    pub async fn run_with_history(
        &self,
        system_prompt: &str,
        user_message: &str,
        history_messages: Vec<ChatMessage>,
        ctx: &RunnerContext,
    ) -> Result<LoopExecutionSummary, crate::error::ExecutorError> {
        let result = self
            .run_with_history_inner(system_prompt, user_message, history_messages, ctx)
            .await;
        self.clear_file_memory_run(ctx).await;
        result
    }

    async fn run_with_history_inner(
        &self,
        system_prompt: &str,
        user_message: &str,
        history_messages: Vec<ChatMessage>,
        ctx: &RunnerContext,
    ) -> Result<LoopExecutionSummary, crate::error::ExecutorError> {
        let mut messages = vec![ChatMessage::system(system_prompt)];

        for msg in history_messages {
            messages.push(msg);
        }

        let call_source = ctx.infer_call_source();
        let last_message = match call_source {
            "agent_call" => {
                let caller = ctx.caller_agent_id.as_deref().unwrap_or("unknown");
                ChatMessage::user(&format!(
                    "来自 [{}] 智能体的请求：\n{}",
                    caller, user_message
                ))
            }
            "return_run" => {
                let caller = ctx.caller_agent_id.as_deref().unwrap_or("unknown");
                ChatMessage::user(&format!(
                    "来自 [{}] 智能体的执行结果：\n{}",
                    caller, user_message
                ))
            }
            _ => ChatMessage::user(user_message),
        };
        messages.push(last_message);

        let mut tool_steps: Vec<ToolStep> = Vec::new();
        let mut total_input_tokens: u64 = 0;
        let mut total_output_tokens: u64 = 0;
        let mut available_inputs: Vec<DpmlDataRef> = Vec::new();

        for iteration in 1..=self.config.max_iterations {
            let step_id = format!("step_{}", iteration);
            tracing::info!("=== Loop Iteration {} ===", iteration);

            if self.is_cancelled() {
                tracing::info!("Run cancelled at start of iteration {}", iteration);
                self.emit_event(
                    "run_cancelled",
                    &serde_json::json!({
                        "run_id": ctx.run_id,
                        "agent_id": ctx.agent_id,
                        "step_id": step_id,
                        "iteration": iteration
                    })
                    .to_string(),
                );

                return Ok(LoopExecutionSummary::stopped(tool_steps, iteration)
                    .with_tokens(total_input_tokens, total_output_tokens));
            }

            let tool_defs = self.tools.filtered_definitions(&ctx.tool_permissions).await;
            tracing::info!("ModelCall: {} tools available", tool_defs.len());

            let model_call_id = format!("model_{}", iteration);
            let mut model_inputs: Vec<DpmlDataRef> = available_inputs.clone();

            let input_ref = match call_source {
                "agent_request" => {
                    // Agent call from another agent via call_agent
                    DpmlDataRef::agent_request(&ctx.run_id, ctx.caller_agent_id.as_deref())
                        .with_content(user_message, self.config.max_content_trunc)
                }
                "agent_result" => {
                    // Return from delegated agent
                    DpmlDataRef {
                        data_type: artifacttrace_core::DataType::AgentResult,
                        data_id: ctx.run_id.clone(),
                        ref_type: artifacttrace_core::RefType::PromptInjection,
                        snapshot: None,
                        size: None,
                        content: Some(
                            user_message
                                .chars()
                                .take(self.config.max_content_trunc)
                                .collect(),
                        ),
                        caller_agent_id: None,
                    }
                }
                _ => DpmlDataRef::user_input("user_message")
                    .with_content(user_message, self.config.max_content_trunc),
            };
            model_inputs.push(input_ref);

            self.emit_event("model_call_started", &serde_json::json!({
                "run_id": ctx.run_id,
                "agent_id": ctx.agent_id,
                "step_id": step_id,
                "model_call_id": model_call_id,
                "model_name": self.llm.model_name(),
                "inputs": model_inputs.iter().map(|i| {
                    let mut json = serde_json::json!({
                        "data_type": i.data_type,
                        "data_id": i.data_id,
                        "ref_type": i.ref_type
                    });
                    if let Some(ref content) = i.content {
                        json["content"] = serde_json::Value::String(content.clone());
                    }
                    if let Some(ref snapshot) = i.snapshot {
                        json["snapshot"] = serde_json::Value::String(snapshot.clone());
                    }
                    if let Some(size) = i.size {
                        json["size"] = serde_json::Value::Number(size.into());
                    }
                    // Add caller_agent_id for agent_request type inputs
                    if i.data_type == artifacttrace_core::DataType::AgentRequest {
                        if let Some(ref caller_id) = ctx.caller_agent_id {
                            json["caller_agent_id"] = serde_json::Value::String(caller_id.clone());
                        }
                    }
                    json
                }).collect::<Vec<_>>()
            }).to_string());

            tracing::info!("Calling LLM...");
            let llm_start = std::time::Instant::now();

            let response = self
                .call_llm_streaming(&messages, &tool_defs, &step_id, &model_call_id, ctx)
                .await?;

            let llm_duration_ms = llm_start.elapsed().as_millis() as u64;
            let token_usage_json = response
                .token_usage
                .as_ref()
                .and_then(|usage| serde_json::to_value(usage).ok());

            if let Some(ref usage) = response.token_usage {
                total_input_tokens += usage.input as u64;
                total_output_tokens += usage.output as u64;
            }

            match response.content {
                LlmResponseContent::Text(text) => {
                    tracing::info!("=== LLM Response (Text) ===");
                    tracing::info!("Content length: {} chars", text.chars().count());

                    self.emit_event(
                        "model_call_completed",
                        &serde_json::json!({
                            "run_id": ctx.run_id,
                            "agent_id": ctx.agent_id,
                            "step_id": step_id,
                            "model_call_id": model_call_id,
                            "model_name": self.llm.model_name(),
                            "content": text,
                            "response_type": "text",
                            "duration_ms": llm_duration_ms,
                            "token_usage": token_usage_json
                        })
                        .to_string(),
                    );
                    self.record_file_memory_observation(&text, ctx).await;

                    tracing::info!("[RUN_IMPL] Text response, returning LoopExecutionSummary::response for run {}", ctx.run_id);
                    return Ok(LoopExecutionSummary::response(text, tool_steps, iteration)
                        .with_tokens(total_input_tokens, total_output_tokens));
                }
                LlmResponseContent::ToolCalls { calls, content } => {
                    tracing::info!("=== LLM Response (Tool Calls) ===");
                    tracing::info!("Tool calls count: {}", calls.len());

                    self.emit_event("model_call_completed", &serde_json::json!({
                        "run_id": ctx.run_id,
                        "agent_id": ctx.agent_id,
                        "step_id": step_id,
                        "model_call_id": model_call_id,
                        "model_name": self.llm.model_name(),
                        "content": content,
                        "response_type": "tool_calls",
                        "tool_calls": calls.iter().map(|c| serde_json::json!({"id": c.id, "name": c.name, "arguments": c.arguments})).collect::<Vec<_>>(),
                        "duration_ms": llm_duration_ms,
                        "token_usage": token_usage_json
                    }).to_string());

                    if let Some(observation) = content.as_deref() {
                        self.record_file_memory_observation(observation, ctx).await;
                    }
                    messages.push(ChatMessage::assistant_with_tool_calls(
                        content.as_deref().unwrap_or(""),
                        calls.clone(),
                    ));

                    tracing::info!("Executing tool calls...");
                    let results = self
                        .execute_tool_calls_with_trace(&calls, ctx, &step_id)
                        .await;

                    available_inputs.clear();

                    for result in &results {
                        let content = match &result.result {
                            Ok(output) => serde_json::to_string(&output.result)
                                .unwrap_or_else(|_| output.result.to_string()),
                            Err(e) => format!("Error: {}", e),
                        };

                        // Persist-to-disk for large tool results (Claude Code pattern)
                        let content_for_messages = persist_or_inline_tool_result(
                            &content,
                            &result.id,
                            ctx.run_dir.as_ref(),
                            self.config.tool_result_warn_threshold,
                            self.config.tool_result_persist_threshold,
                        );
                        messages.push(ChatMessage::tool_result(
                            &result.id,
                            &result.name,
                            content_for_messages,
                        ));

                        tool_steps.push(ToolStep::new(
                            result.id.clone(),
                            result.name.clone(),
                            result.arguments.clone(),
                            content.clone(),
                        ));

                        available_inputs.push(
                            DpmlDataRef::tool_output(&result.id)
                                .with_content(&content, self.config.max_content_trunc),
                        );

                        for file in &result.input_files {
                            available_inputs.push(DpmlDataRef::file_read(file));
                        }
                    }
                }
            }

            tracing::info!("=== Iteration {} Complete ===", iteration);
        }

        Ok(
            LoopExecutionSummary::max_iterations(tool_steps, self.config.max_iterations)
                .with_tokens(total_input_tokens, total_output_tokens),
        )
    }

    async fn record_file_memory_observation(&self, observation: &str, ctx: &RunnerContext) {
        let Some(service) = self
            .file_memory
            .as_ref()
            .filter(|service| service.facets_enabled())
        else {
            return;
        };
        if let Err(error) = service
            .record_observation(observation, &ctx.agent_id, &ctx.run_id)
            .await
        {
            tracing::warn!(%error, run_id = %ctx.run_id, "failed to record file-memory observation");
        }
    }

    async fn clear_file_memory_run(&self, ctx: &RunnerContext) {
        let Some(service) = self
            .file_memory
            .as_ref()
            .filter(|service| service.facets_enabled())
        else {
            return;
        };
        service.clear_run(&ctx.run_id).await;
    }

    /// Run the agentic loop (without history).
    pub async fn run(
        &self,
        system_prompt: &str,
        user_message: &str,
        ctx: &RunnerContext,
    ) -> Result<super::types::LoopOutcome, crate::error::ExecutorError> {
        let summary = self
            .run_with_history(system_prompt, user_message, Vec::new(), ctx)
            .await?;
        Ok(summary.outcome)
    }
}
