//! ModelCall 执行器

use artifacttrace_core::{ModelCall, ModelCallStatus, ModelCallError};
use crate::{Executor, ExecutionContext, ExecutionResult};

/// ModelCall 执行器
///
/// Note: Actual LLM calls are now handled by artifacttrace_llm crate.
/// This executor is a placeholder for ModelCall status tracking.
pub struct ModelExecutor;

impl ModelExecutor {
    pub fn new() -> Self {
        Self
    }

    /// 执行 ModelCall
    pub async fn execute_model_call(&self, model_call: &mut ModelCall) -> Result<ExecutionResult, crate::error::ExecutorError> {
        model_call.status = ModelCallStatus::Running;
        model_call.execution.started_at = Some(chrono::Utc::now());

        let result = match model_call.model.provider.as_str() {
            "openai" => self.execute_openai(model_call).await,
            "claude" => self.execute_claude(model_call).await,
            "kimi" => self.execute_kimi(model_call).await,
            provider => Err(crate::error::ExecutorError::UnsupportedProvider(provider.to_string())),
        };

        match result {
            Ok(res) => {
                model_call.status = ModelCallStatus::Completed;
                model_call.result.success = res.success;
                if let Some(output) = &res.output {
                    if let Some(text) = output.as_str() {
                        model_call.result.content = Some(text.to_string());
                    } else {
                        model_call.result.content = Some(output.to_string());
                    }
                }
                Ok(res)
            }
            Err(e) => {
                model_call.status = ModelCallStatus::Failed;
                model_call.result.success = false;
                model_call.result.error = Some(ModelCallError {
                    code: "MODEL_ERROR".to_string(),
                    message: e.to_string(),
                });
                Err(e)
            }
        }
    }

    async fn execute_openai(&self, _model_call: &ModelCall) -> Result<ExecutionResult, crate::error::ExecutorError> {
        Ok(ExecutionResult {
            success: true,
            output: Some(serde_json::json!("")),
            error: None,
            artifacts: Vec::new(),
        })
    }

    async fn execute_claude(&self, _model_call: &ModelCall) -> Result<ExecutionResult, crate::error::ExecutorError> {
        Ok(ExecutionResult {
            success: true,
            output: Some(serde_json::json!("")),
            error: None,
            artifacts: Vec::new(),
        })
    }

    async fn execute_kimi(&self, _model_call: &ModelCall) -> Result<ExecutionResult, crate::error::ExecutorError> {
        Ok(ExecutionResult {
            success: true,
            output: Some(serde_json::json!("")),
            error: None,
            artifacts: Vec::new(),
        })
    }
}

impl Default for ModelExecutor {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl Executor for ModelExecutor {
    async fn execute(&self, _context: &ExecutionContext) -> Result<ExecutionResult, crate::error::ExecutorError> {
        Ok(ExecutionResult {
            success: true,
            output: None,
            error: None,
            artifacts: Vec::new(),
        })
    }
}