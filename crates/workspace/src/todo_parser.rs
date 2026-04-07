//! TODO.md 解析器

use serde::{Deserialize, Serialize};

/// TODO 文档
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TodoDocument {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frontmatter: Option<Frontmatter>,
    pub title: String,
    pub status: TaskStatus,
    pub tasks: Vec<TaskItem>,
    pub execution_log: Vec<ExecutionRecord>,
    pub artifacts: Vec<ArtifactEntry>,
}

/// YAML Frontmatter
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Frontmatter {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assigned_agent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_run: Option<String>,
}

/// 任务状态
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TaskStatus {
    pub current_status: String,
    pub created_at: String,
    pub priority: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assigned_agent: Option<String>,
}

/// 任务项
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskItem {
    pub id: Option<String>,
    pub description: String,
    pub status: TaskItemStatus,
    pub assigned_agent: Option<String>,
    pub expected_output: Option<String>,
    pub parent_id: Option<String>,
}

/// 任务项状态
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskItemStatus {
    Pending,
    InProgress,
    Completed,
    Failed,
    WaitingConfirmation,
    Cancelled,
}

/// 执行记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionRecord {
    pub timestamp: String,
    pub action: String,
    pub executor: String,
    pub result: String,
    pub run_id: Option<String>,
}

/// 产物条目
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtifactEntry {
    pub name: String,
    pub artifact_type: String,
    pub path: String,
    pub created_at: String,
    pub created_by: String,
}

/// TODO 解析器
pub struct TodoParser;

impl TodoParser {
    /// 解析整个 TODO.md 文件
    pub fn parse(content: &str) -> Result<TodoDocument, crate::error::WorkspaceError> {
        let mut doc = TodoDocument::default();

        // 解析 frontmatter
        if content.starts_with("---\n") {
            if let Some(end) = content[4..].find("\n---\n") {
                let fm_content = &content[4..end+4];
                doc.frontmatter = Some(serde_yaml::from_str(fm_content)
                    .map_err(|e| crate::error::WorkspaceError::ParseError(e.to_string()))?);
            }
        }

        // 简化解析：提取标题和状态
        for line in content.lines() {
            if line.starts_with("# ") {
                doc.title = line[2..].to_string();
            }
        }

        doc.status = TaskStatus {
            current_status: "pending".to_string(),
            created_at: chrono::Utc::now().format("%Y-%m-%d").to_string(),
            priority: "medium".to_string(),
            assigned_agent: None,
        };

        Ok(doc)
    }

    /// 解析任务清单
    pub fn parse_tasks(&self, _content: &str) -> Vec<TaskItem> {
        // TODO: 实现完整的任务解析
        Vec::new()
    }

    /// 解析执行记录表
    pub fn parse_execution_log(&self, _content: &str) -> Vec<ExecutionRecord> {
        // TODO: 实现完整的执行记录解析
        Vec::new()
    }
}