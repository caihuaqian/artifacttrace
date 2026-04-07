//! ArtifactTrace Executor - 执行引擎
//!
//! 负责 Step 调度、ToolCall/ModelCall 执行、子 Agent 派生
//!
//! # Runner 模块
//!
//! `runner` 模块提供基于 IronClaw 设计的 Agentic Loop 实现：
//! - `Tool` trait：定义工具接口，兼容 OpenAI Function Calling API
//! - `ToolRegistry`：工具注册和管理
//! - `AgenticLoop`：核心执行引擎，实现 LLM 调用 → 工具执行 → 循环
//! - `RunExecutor`：完整的 Run 执行器，整合所有组件
//!
//! # 快速开始
//!
//! ```ignore
//! use artifacttrace_executor::{RunExecutor, ToolRegistry, register_builtin_tools};
//! use artifacttrace_llm::OpenAiProvider;
//! use artifacttrace_trace::FileTracer;
//! use artifacttrace_core::{Run, Agent};
//! use std::sync::Arc;
//!
//! #[tokio::main]
//! async fn main() {
//!     // 1. 创建工具注册表并注册内置工具
//!     let tools = Arc::new(ToolRegistry::new());
//!     register_builtin_tools(&tools);
//!
//!     // 2. 创建 LLM Provider
//!     let llm = Arc::new(OpenAiProvider::with_openai(
//!         "sk-xxx".to_string(),
//!         "gpt-4".to_string(),
//!     ));
//!
//!     // 3. 创建 Tracer
//!     let tracer = Arc::new(FileTracer::new("./trace.jsonl"));
//!
//!     // 4. 创建 RunExecutor
//!     let executor = RunExecutor::new(llm, tools, tracer);
//!
//!     // 5. 执行 Run
//!     let mut run = Run::new("run_001", "task_001", "agent_001");
//!     let agent = Agent::new("agent_001", "代码助手");
//!
//!     let result = executor.execute(
//!         &mut run,
//!         &agent,
//!         "你是一个有帮助的助手。",
//!         "读取 README.md 文件",
//!     ).await.unwrap();
//!
//!     println!("结果: {}", result.output);
//! }
//! ```

pub mod executor;
pub mod tool_executor;
pub mod model_executor;
pub mod error;
pub mod runner;

pub use executor::{Executor, RunExecutor as OldRunExecutor, ExecutionContext, ExecutionResult};
pub use tool_executor::ToolExecutor;
pub use model_executor::ModelExecutor;
pub use error::ExecutorError;

// Re-export runner types
pub use runner::{
    // Tool types
    Tool, ToolError, ToolOutput,
    // Registry
    ToolRegistry,
    // Context
    RunnerContext,
    // Loop
    AgenticLoop, LoopConfig, LoopOutcome, LoopExecutionSummary, ToolCallResult, ToolStep,
    // Built-in tools
    ReadFileTool, WriteFileTool, ApplyPatchTool,
    // Run executor
    RunExecutor, RunResult, RunExecutorConfig,
    // Helper
    register_builtin_tools,
};

// Re-export LLM types from artifacttrace_llm (including ToolDefinition for tools)
pub use artifacttrace_llm::{
    LlmProvider, LlmResponse, ChatMessage, ToolCallRequest, ToolDefinition,
    OpenAiProvider,
};