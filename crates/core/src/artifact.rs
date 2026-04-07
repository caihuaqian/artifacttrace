//! Artifact 对象定义

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Artifact 类型
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactType {
    /// 文件
    File,
    /// 目录
    Directory,
    /// 引用
    Reference,
}

/// Artifact - 执行过程中产生的产物
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Artifact {
    /// 唯一标识符
    pub id: String,
    /// 所属 Step ID
    pub step_id: String,
    /// 所属 Run ID
    pub run_id: String,
    /// 产物类型
    #[serde(rename = "type")]
    pub artifact_type: ArtifactType,
    /// 文件路径
    pub path: String,
    /// MIME 类型
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    /// 文件大小（字节）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    /// 创建时间
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at: Option<DateTime<Utc>>,
    /// 创建者 Agent ID
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_by: Option<String>,
    /// 溯源关系
    #[serde(default)]
    pub derived_from: Vec<DerivedFrom>,
    /// 内容指纹
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_hash: Option<String>,
    /// 元数据
    #[serde(default)]
    pub metadata: ArtifactMetadata,
}

/// 溯源关系
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DerivedFrom {
    /// 父产物 ID
    pub artifact_id: String,
    /// 关系类型
    pub relation: String,
}

/// Artifact 元数据
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ArtifactMetadata {
    /// 描述
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// 标签
    #[serde(default)]
    pub tags: Vec<String>,
}

impl Artifact {
    pub fn new(id: impl Into<String>, step_id: impl Into<String>, run_id: impl Into<String>, artifact_type: ArtifactType, path: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            step_id: step_id.into(),
            run_id: run_id.into(),
            artifact_type,
            path: path.into(),
            mime_type: None,
            size_bytes: None,
            created_at: Some(Utc::now()),
            created_by: None,
            derived_from: Vec::new(),
            content_hash: None,
            metadata: ArtifactMetadata::default(),
        }
    }
}