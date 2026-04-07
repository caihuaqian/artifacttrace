//! 工作区管理

use std::path::{Path, PathBuf};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// 工作区
#[derive(Debug, Clone)]
pub struct Workspace {
    pub root: PathBuf,
    pub config: WorkspaceConfig,
}

/// 工作区配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceConfig {
    pub version: String,
    pub created_at: DateTime<Utc>,
    pub root_path: PathBuf,
}

/// 工作区管理器
pub struct WorkspaceManager;

impl WorkspaceManager {
    /// 初始化新的工作区
    pub fn init(path: &Path) -> Result<Workspace, crate::error::WorkspaceError> {
        use std::fs;

        // 检查目录是否已存在
        if path.exists() {
            return Err(crate::error::WorkspaceError::AlreadyExists);
        }

        // 创建顶层目录
        let dirs = ["agents", "tasks", "archived", "trace"];
        for dir in &dirs {
            fs::create_dir_all(path.join(dir))?;
        }

        // 创建全局 trace 文件
        fs::write(path.join("trace/trace.jsonl"), "")?;

        // 创建 workspace.yaml 配置
        let config = WorkspaceConfig {
            version: "1.0.0".to_string(),
            created_at: Utc::now(),
            root_path: path.to_path_buf(),
        };

        let config_path = path.join("workspace.yaml");
        let config_yaml = serde_yaml::to_string(&config)
            .map_err(|e| crate::error::WorkspaceError::ConfigError(e.to_string()))?;
        fs::write(&config_path, config_yaml)?;

        Ok(Workspace {
            root: path.to_path_buf(),
            config,
        })
    }

    /// 加载已有工作区
    pub fn load(path: &Path) -> Result<Workspace, crate::error::WorkspaceError> {
        use std::fs;

        let config_path = path.join("workspace.yaml");

        if !config_path.exists() {
            return Err(crate::error::WorkspaceError::NotAWorkspace);
        }

        let config_content = fs::read_to_string(&config_path)?;
        let config: WorkspaceConfig = serde_yaml::from_str(&config_content)
            .map_err(|e| crate::error::WorkspaceError::ConfigError(e.to_string()))?;

        // 验证目录结构
        let required_dirs = ["agents", "tasks", "trace"];
        for dir in &required_dirs {
            if !path.join(dir).exists() {
                return Err(crate::error::WorkspaceError::MissingDirectory(dir.to_string()));
            }
        }

        Ok(Workspace {
            root: path.to_path_buf(),
            config,
        })
    }
}