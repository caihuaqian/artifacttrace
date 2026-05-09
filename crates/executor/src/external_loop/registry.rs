//! External Agent Registry
//!
//! 读取 tasks/{taskId}/.at/external_agents/ 目录下的配置。
//! 每个实例一个 {agentId}.yaml 文件。

use std::path::{Path, PathBuf};
use std::fs;
use chrono::Utc;
use artifacttrace_core::{
    SessionYaml, RegistryYaml, ExternalAgentConfig,
    SessionStatus, AgentStatus, ExternalAgentType,
};
use crate::error::ExecutorError;

/// 外部智能体 Registry
pub struct ExternalAgentRegistry {
    task_id: String,
    base_dir: PathBuf,
    workspace_dir: PathBuf,
}

impl ExternalAgentRegistry {
    /// 加载 Registry（目录不存在不报错，返回空 Registry）
    pub fn load(task_id: &str, workspace_dir: &Path) -> Result<Self, ExecutorError> {
        let base_dir = workspace_dir
            .join("tasks")
            .join(task_id)
            .join(".at")
            .join("external_agents");

        // 目录不存在时，仍然返回 Registry（list 时返回空列表）
        Ok(Self {
            task_id: task_id.to_string(),
            base_dir,
            workspace_dir: workspace_dir.to_path_buf(),
        })
    }

    /// 列出所有 agent 实例（读取目录下所有 .yaml 文件）
    pub fn list(&self) -> Result<Vec<AgentStatus>, ExecutorError> {
        let mut statuses = Vec::new();

        // 目录不存在，返回空列表
        if !self.base_dir.exists() {
            return Ok(statuses);
        }

        // 遍历目录下所有 .yaml 文件
        if let Ok(entries) = fs::read_dir(&self.base_dir) {
            for entry in entries.flatten() {
                let path = entry.path();

                // 只读取 .yaml 文件
                if path.extension().map(|e| e == "yaml").unwrap_or(false) {
                    // 文件名格式：{agentId}.yaml
                    if let Some(_agent_id_from_filename) = path.file_stem().and_then(|s| s.to_str()) {
                        // 尝试解析 YAML
                        if let Ok(session) = SessionYaml::from_file(&path) {
                            statuses.push(AgentStatus {
                                agent_id: session.agent_id.clone(),
                                status: session.status.clone(),
                                context_sync_at: None,  // 暂不使用
                                last_run_summary: session.last_run_summary.clone(),
                            });
                        }
                    }
                }
            }
        }

        Ok(statuses)
    }

    /// 获取单个 agent 的 session 配置
    pub fn get(&self, agent_id: &str) -> Result<Option<SessionYaml>, ExecutorError> {
        // 新方案：{agentId}.yaml 文件直接在 base_dir 下
        let session_path = self.base_dir.join(format!("{}.yaml", agent_id));

        if !session_path.exists() {
            return Ok(None);
        }

        let session = SessionYaml::from_file(&session_path)
            .map_err(|e| ExecutorError::ConfigError(e.to_string()))?;

        Ok(Some(session))
    }

    /// 初始化 agent session（创建 {agentId}.yaml）
    /// 注意：这个方法现在应该由 external_agent 工具的 create action 调用
    /// 这里保留是为了兼容旧的 WebSocket 接口
    pub fn init_session(&self, agent_id: &str, created_by: &str) -> Result<SessionYaml, ExecutorError> {
        // 检查是否已存在
        let session_path = self.base_dir.join(format!("{}.yaml", agent_id));
        if session_path.exists() {
            return Err(ExecutorError::ConfigError(format!("Agent already exists: {}", agent_id)));
        }

        // 确保目录存在
        fs::create_dir_all(&self.base_dir)
            .map_err(|e| ExecutorError::IoError(format!("创建目录失败: {}", e)))?;

        // 创建基础 session（实际 init 由 runner.sh 执行）
        // 注意：这个方法是旧接口，现在应该使用 external_agent 工具
        // 这里的字段都是默认值，实际使用时会被 external_agent 工具覆盖
        let session = SessionYaml {
            agent_id: agent_id.to_string(),
            template_id: String::new(),  // 需要从模板获取
            status: SessionStatus::Uninitialized,
            created_at: Some(Utc::now()),
            created_by: Some(created_by.to_string()),
            task_dir: None,
            agent_type: ExternalAgentType::Cli,  // 默认 cli
            runner_path: String::new(),  // 需要从模板获取
            workspace_dir: Some(self.workspace_dir.clone()),
            default_timeout_secs: 300,
            required_env_vars: vec![
                "RUN_ID".to_string(),
                "WORKSPACE_DIR".to_string(),
                "MSG_FILE".to_string(),
                "TIMEOUT_SECS".to_string(),
            ],
            custom_env_vars: None,
            init_result: None,
            last_run_id: None,
            last_run_summary: None,
            last_run_at: None,
        };

        session.to_file(&session_path)
            .map_err(|e| ExecutorError::ConfigError(e.to_string()))?;

        Ok(session)
    }

    /// 更新 session.yaml（执行完成后）
    pub fn update_session(&self, agent_id: &str, session_id: &str, run_id: &str) -> Result<(), ExecutorError> {
        let session_path = self.base_dir.join(format!("{}.yaml", agent_id));

        if !session_path.exists() {
            return Err(ExecutorError::ConfigError(format!("Session not found: {}", agent_id)));
        }

        let mut session = SessionYaml::from_file(&session_path)
            .map_err(|e| ExecutorError::ConfigError(e.to_string()))?;

        session.status = SessionStatus::Ready;
        session.last_run_id = Some(run_id.to_string());
        session.last_run_at = Some(Utc::now());

        session.to_file(&session_path)
            .map_err(|e| ExecutorError::ConfigError(e.to_string()))?;

        Ok(())
    }

    /// 更新 session.yaml（init 完成后，合并 custom_env_vars）
    pub fn update_session_with_custom_env_vars(
        &self,
        agent_id: &str,
        run_id: &str,
        new_vars: std::collections::HashMap<String, String>,
    ) -> Result<(), ExecutorError> {
        let session_path = self.base_dir.join(format!("{}.yaml", agent_id));

        if !session_path.exists() {
            return Err(ExecutorError::ConfigError(format!("Session not found: {}", agent_id)));
        }

        let mut session = SessionYaml::from_file(&session_path)
            .map_err(|e| ExecutorError::ConfigError(e.to_string()))?;

        // 合并 custom_env_vars（init 返回值优先）
        let mut merged_vars = session.custom_env_vars.clone().unwrap_or_default();
        for (key, value) in new_vars {
            merged_vars.insert(key, value);
        }
        session.custom_env_vars = Some(merged_vars);

        session.status = SessionStatus::Ready;
        session.last_run_id = Some(run_id.to_string());
        session.last_run_at = Some(Utc::now());

        tracing::info!("update_session_with_custom_env_vars: merged custom_env_vars = {:?}", session.custom_env_vars);

        session.to_file(&session_path)
            .map_err(|e| ExecutorError::ConfigError(e.to_string()))?;

        Ok(())
    }

    /// 更新 session 状态（用于 init 失败等场景）
    pub fn update_session_status(
        &self,
        agent_id: &str,
        status: SessionStatus,
    ) -> Result<(), ExecutorError> {
        let session_path = self.base_dir.join(format!("{}.yaml", agent_id));

        if !session_path.exists() {
            return Err(ExecutorError::ConfigError(format!("Session not found: {}", agent_id)));
        }

        let mut session = SessionYaml::from_file(&session_path)
            .map_err(|e| ExecutorError::ConfigError(e.to_string()))?;

        tracing::info!("update_session_status: {} -> {:?}", agent_id, status);
        session.status = status;

        session.to_file(&session_path)
            .map_err(|e| ExecutorError::ConfigError(e.to_string()))?;

        Ok(())
    }

    /// 生成 run_id（格式: run_YYYYMMDD_HHMMSS_XXXX，四位随机 hex）
    pub fn generate_run_id(&self) -> String {
        let now = Utc::now();
        let random_hex = format!("{:04x}", rand::random::<u16>());
        format!("run_{}_{}_{}", now.format("%Y%m%d"), now.format("%H%M%S"), random_hex)
    }
}