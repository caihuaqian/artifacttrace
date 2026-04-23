//! ArtifactTrace Core - 核心对象定义
//!
//! 定义 Agent, Task, Run, Step, ToolCall, ModelCall, Artifact, TraceEvent 等核心对象
//! 以及全局配置 Settings

pub mod config;
pub mod agent;
pub mod task;
pub mod run;
pub mod step;
pub mod tool_call;
pub mod tool_call_info;
pub mod model_call;
pub mod artifact;
pub mod trace_event;
pub mod version;
pub mod error;
pub mod context;

pub use config::{Settings, ApiConfig, ModelProvider, ModelDefinition, ModelCost, settings, validate_token, reload_settings};
pub use agent::{Agent, AgentMetadata, ToolPermissions, ToolPermissionMode};
pub use task::{Task, TaskStatus};
pub use run::{Run, RunStatus, RunWorkspace};
pub use step::{Step, StepType, StepStatus};
pub use tool_call::{ToolCall, ToolType, ToolCallStatus, ToolCallError};
pub use tool_call_info::{ToolCallInfo, ExecutionMode};
pub use model_call::{ModelCall, ModelConfig, ModelCallStatus, ModelCallError};
pub use artifact::{Artifact, ArtifactType};
pub use trace_event::{
    TraceEvent, TraceEventType, ToolCallInfo as TraceToolCallInfo,
    // DPML types
    DpmlTail, DpmlHead, DpmlProperties,
    DpmlDataRef, DataType, RefType,
    AlgorithmRef, AlgorithmType,
    SideEffect, SideEffectType, ExecutionStatus,
};
pub use version::{CommitType, IndexRecord, BlobInfo, FileVersion, FileVersionContent};
pub use error::CoreError;
pub use context::{RunStartContext, TextSelection, TabAttentionContext, TabInfo};