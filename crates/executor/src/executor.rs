//! 执行器

use std::sync::Arc;
use artifacttrace_core::{DpmlHead, Run, RunStatus, Step, StepStatus, TraceEvent, TraceEventType};
use artifacttrace_trace::Tracer;

/// Run 执行器
pub struct RunExecutor<T: Tracer> {
    tracer: Arc<T>,
}

impl<T: Tracer + 'static> RunExecutor<T> {
    pub fn new(tracer: Arc<T>) -> Self {
        Self { tracer }
    }

    /// 启动 Run
    pub async fn start_run(&self, run: &mut Run) -> Result<(), crate::error::ExecutorError> {
        run.status = RunStatus::Running;
        run.stats.started_at = Some(chrono::Utc::now());

        // 记录 trace
        let event = TraceEvent::new(TraceEventType::RunStarted, &run.id, &run.agent_id);
        self.tracer.append(&event).await?;

        Ok(())
    }

    /// 完成 Run
    pub async fn complete_run(&self, run: &mut Run) -> Result<(), crate::error::ExecutorError> {
        run.status = RunStatus::Completed;
        run.stats.completed_at = Some(chrono::Utc::now());

        // 记录 trace
        let event = TraceEvent::new(TraceEventType::RunCompleted, &run.id, &run.agent_id)
            .with_head(DpmlHead::success());
        self.tracer.append(&event).await?;

        Ok(())
    }

    /// 执行 Step
    pub async fn execute_step(&self, step: &mut Step) -> Result<(), crate::error::ExecutorError> {
        step.status = StepStatus::Running;
        step.result.started_at = Some(chrono::Utc::now());

        // Note: Step lifecycle is tracked via ModelCall/ToolCall events, not standalone Step events

        Ok(())
    }
}

/// 通用执行器 trait
#[async_trait::async_trait]
pub trait Executor: Send + Sync {
    async fn execute(&self, context: &ExecutionContext) -> Result<ExecutionResult, crate::error::ExecutorError>;
}

/// 执行上下文
#[derive(Debug, Clone)]
pub struct ExecutionContext {
    pub run_id: String,
    pub step_id: String,
    pub agent_id: String,
    pub workspace_root: String,
}

/// 执行结果
#[derive(Debug, Clone)]
pub struct ExecutionResult {
    pub success: bool,
    pub output: Option<serde_json::Value>,
    pub error: Option<String>,
    pub artifacts: Vec<String>,
}