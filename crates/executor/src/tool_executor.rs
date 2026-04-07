//! ToolCall 执行器

use artifacttrace_core::{ToolCall, ToolType, ToolCallStatus, ToolCallError};
use crate::{Executor, ExecutionContext, ExecutionResult};

/// ToolCall 执行器
pub struct ToolExecutor;

#[async_trait::async_trait]
impl Executor for ToolExecutor {
    async fn execute(&self, _context: &ExecutionContext) -> Result<ExecutionResult, crate::error::ExecutorError> {
        Ok(ExecutionResult {
            success: true,
            output: None,
            error: None,
            artifacts: Vec::new(),
        })
    }
}

impl ToolExecutor {
    /// 执行 ToolCall
    pub async fn execute_tool_call(&self, tool_call: &mut ToolCall) -> Result<ExecutionResult, crate::error::ExecutorError> {
        tool_call.status = ToolCallStatus::Running;
        tool_call.execution.started_at = Some(chrono::Utc::now());

        let result = match &tool_call.tool_type {
            ToolType::FileRead => self.execute_file_read(tool_call).await,
            ToolType::FileWrite => self.execute_file_write(tool_call).await,
            ToolType::CliExec => self.execute_cli(tool_call).await,
            ToolType::BrowserSearch => self.execute_browser_search(tool_call).await,
            ToolType::SpawnAgent => self.execute_spawn_agent(tool_call).await,
            ToolType::Custom(name) => self.execute_custom_tool(name, tool_call).await,
            _ => Ok(ExecutionResult {
                success: false,
                output: None,
                error: Some(format!("Unsupported tool type: {:?}", tool_call.tool_type)),
                artifacts: Vec::new(),
            }),
        };

        match result {
            Ok(res) => {
                tool_call.status = ToolCallStatus::Completed;
                tool_call.result.success = res.success;
                tool_call.result.output = res.output.clone();
                tool_call.result.error = res.error.clone().map(|e| ToolCallError {
                    code: "EXECUTION_ERROR".to_string(),
                    message: e,
                    details: serde_json::Value::Null,
                });
                Ok(res)
            }
            Err(e) => {
                tool_call.status = ToolCallStatus::Failed;
                tool_call.result.success = false;
                tool_call.result.error = Some(ToolCallError {
                    code: "EXECUTION_ERROR".to_string(),
                    message: e.to_string(),
                    details: serde_json::Value::Null,
                });
                Err(e)
            }
        }
    }

    async fn execute_file_read(&self, _tool_call: &ToolCall) -> Result<ExecutionResult, crate::error::ExecutorError> {
        Ok(ExecutionResult {
            success: true,
            output: Some(serde_json::json!({"content": ""})),
            error: None,
            artifacts: Vec::new(),
        })
    }

    async fn execute_file_write(&self, _tool_call: &ToolCall) -> Result<ExecutionResult, crate::error::ExecutorError> {
        Ok(ExecutionResult {
            success: true,
            output: None,
            error: None,
            artifacts: Vec::new(),
        })
    }

    async fn execute_cli(&self, _tool_call: &ToolCall) -> Result<ExecutionResult, crate::error::ExecutorError> {
        Ok(ExecutionResult {
            success: true,
            output: None,
            error: None,
            artifacts: Vec::new(),
        })
    }

    async fn execute_browser_search(&self, _tool_call: &ToolCall) -> Result<ExecutionResult, crate::error::ExecutorError> {
        Ok(ExecutionResult {
            success: true,
            output: None,
            error: None,
            artifacts: Vec::new(),
        })
    }

    async fn execute_spawn_agent(&self, _tool_call: &ToolCall) -> Result<ExecutionResult, crate::error::ExecutorError> {
        Ok(ExecutionResult {
            success: true,
            output: None,
            error: None,
            artifacts: Vec::new(),
        })
    }

    async fn execute_custom_tool(&self, name: &str, _tool_call: &ToolCall) -> Result<ExecutionResult, crate::error::ExecutorError> {
        Ok(ExecutionResult {
            success: false,
            output: None,
            error: Some(format!("Unknown custom tool: {}", name)),
            artifacts: Vec::new(),
        })
    }
}