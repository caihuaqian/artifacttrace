//! ArtifactTrace Core - 核心对象定义
//!
//! 定义核心对象: Agent, Task, Run, Step, ToolCall, ModelCall, Artifact, TraceEvent
//! 以及全局配置 Settings、版本管理 types、工具执行信息 ToolCallInfo

pub mod agent;
pub mod artifact;
pub mod config;
pub mod context;
pub mod error;
pub mod external_agent;
pub mod injection_plan;
pub mod local_sessions;
pub mod model_call;
pub mod run;
pub mod step;
pub mod task;
pub mod tool_call;
pub mod trace_event;
pub mod version;

pub use agent::{Agent, AgentMetadata, ToolPermissionMode, ToolPermissions};
pub use artifact::{Artifact, ArtifactType};
pub use config::{
    reload_settings, settings, validate_token, ApiConfig, FileMemoryConfig, FileMemoryProfile,
    ModelCost, ModelDefinition, ModelProvider, Settings,
};
pub use context::{RunStartContext, TabAttentionContext, TabInfo, TextSelection};
pub use error::CoreError;
pub use external_agent::{
    AgentStatus, ExternalAgentConfig, ExternalAgentType, ExternalCallResult, RegistryYaml,
    RunnerEnv, SessionStatus, SessionYaml,
};
pub use injection_plan::{ExcerptStrategy, ExcludedItem, InjectMode, InjectionItem, InjectionPlan};
pub use model_call::{ModelCall, ModelCallError, ModelCallStatus, ModelConfig};
pub use run::{Run, RunStatus, RunWorkspace};
pub use step::{Step, StepStatus, StepType};
pub use task::{Task, TaskStatus};
pub use tool_call::{
    ExecutionMode, ToolCall, ToolCallError, ToolCallInfo, ToolCallStatus, ToolType,
};
pub use trace_event::{
    AlgorithmRef,
    AlgorithmType,
    DataType,
    DpmlDataRef,
    DpmlHead,
    DpmlProperties,
    // DPML types
    DpmlTail,
    ExecutionStatus,
    RefType,
    SideEffect,
    SideEffectType,
    ToolCallInfo as TraceToolCallInfo,
    TraceEvent,
    TraceEventType,
};
pub use version::{BlobInfo, CommitType, FileVersion, FileVersionContent, IndexRecord};
