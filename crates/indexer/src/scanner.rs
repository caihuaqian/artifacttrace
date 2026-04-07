//! Workspace 扫描器
//!
//! 遍历 tasks 目录，解析所有 trace.jsonl

use walkdir::WalkDir;
use std::path::PathBuf;
use std::time::Instant;

use crate::error::{IndexerError, Result};
use crate::schema::{ArtifactRecord, RunRecord, RunFileRelation};
use crate::trace_parser::parse_trace_from_path;

/// 扫描结果
#[derive(Debug, Clone, Default)]
pub struct ScanResult {
    /// Run 记录
    pub runs: Vec<RunRecord>,
    /// Artifact 记录
    pub artifacts: Vec<ArtifactRecord>,
    /// Run-File 关系
    pub relations: Vec<RunFileRelation>,
    /// 扫描耗时（毫秒）
    pub duration_ms: u64,
}

/// Workspace 扫描器
#[derive(Debug)]
pub struct WorkspaceScanner {
    workspace_root: PathBuf,
}

impl WorkspaceScanner {
    /// 创建新的扫描器
    pub fn new(workspace_root: PathBuf) -> Self {
        Self { workspace_root }
    }

    /// 扫描所有 trace.jsonl
    pub fn scan_all(&self) -> Result<ScanResult> {
        let start = Instant::now();
        let mut result = ScanResult::default();

        let tasks_dir = self.workspace_root.join("tasks");

        tracing::debug!("WorkspaceScanner::scan_all: workspace_root={:?}, tasks_dir={:?}",
            self.workspace_root, tasks_dir);

        // 检查 tasks_dir 是否存在且是目录
        if !tasks_dir.exists() {
            tracing::debug!("tasks_dir does not exist, returning empty result");
            return Ok(result);
        }

        if !tasks_dir.is_dir() {
            tracing::error!("tasks_dir {:?} is not a directory!", tasks_dir);
            return Err(IndexerError::InvalidTraceFile(format!(
                "tasks path {:?} is not a directory", tasks_dir
            )));
        }

        // 遍历 tasks 目录
        // 路径深度: tasks/{task_id}/.at/run/{run_id}/trace.jsonl = 5层
        for entry in WalkDir::new(&tasks_dir)
            .min_depth(1)
            .max_depth(6)
            .into_iter()
            .filter_map(|e| {
                if let Err(ref err) = e {
                    tracing::warn!("WalkDir error: {}", err);
                }
                e.ok()
            })
        {
            // 寻找 trace.jsonl 文件
            if entry.file_name() == "trace.jsonl" {
                let trace_path = entry.path();
                tracing::debug!(">>> Found trace.jsonl: {:?}", trace_path);

                // 从路径提取 task_id
                // 路径格式: tasks/{task_id}/.at/run/{run_id}/trace.jsonl
                let task_id = self.extract_task_id(trace_path);

                if let Some(task_id) = task_id {
                    tracing::debug!(">>> Extracted task_id={}, parsing...", task_id);
                    // 解析 trace 文件
                    match parse_trace_from_path(trace_path, &task_id) {
                        Ok(parse_result) => {
                            tracing::debug!(
                                ">>> Parse OK: {} runs, {} relations",
                                if parse_result.run.is_some() { 1 } else { 0 },
                                parse_result.relations.len()
                            );
                            // 合并结果
                            if let Some(run) = parse_result.run {
                                result.runs.push(run);
                            }

                            // artifacts 表只存储用户手动 mark 的文件，trace 解析不再自动创建
                            result.relations.extend(parse_result.relations);
                        }
                        Err(e) => {
                            tracing::error!(">>> Parse FAILED: {:?}, error: {}", trace_path, e);
                        }
                    }
                } else {
                    tracing::warn!(">>> Could not extract task_id from path: {:?}", trace_path);
                }
            }
        }

        tracing::debug!(
            "Scan completed: {} runs, {} relations",
            result.runs.len(),
            result.relations.len()
        );

        result.duration_ms = start.elapsed().as_millis() as u64;

        Ok(result)
    }

    /// 从 trace.jsonl 路径提取 task_id
    fn extract_task_id(&self, trace_path: &std::path::Path) -> Option<String> {
        // 路径格式: tasks/{task_id}/.at/run/{run_id}/trace.jsonl
        // 需要找到 tasks 目录下的第一级子目录名

        let tasks_dir = self.workspace_root.join("tasks");

        // 从 trace_path 向上找到 task_id
        let mut current = trace_path.parent(); // 去掉 trace.jsonl

        while let Some(path) = current {
            if path.starts_with(&tasks_dir) {
                // 找到 .at 目录的父目录，就是 task_id
                if path.file_name() == Some(std::ffi::OsStr::new("run")) {
                    // run 目录的父目录是 .at
                    if let Some(at_dir) = path.parent() {
                        if at_dir.file_name() == Some(std::ffi::OsStr::new(".at")) {
                            // .at 的父目录就是 task 目录
                            if let Some(task_dir) = at_dir.parent() {
                                if let Some(task_id) = task_dir.file_name() {
                                    return Some(task_id.to_string_lossy().to_string());
                                }
                            }
                        }
                    }
                }
                current = path.parent();
            } else {
                break;
            }
        }

        None
    }

    /// 获取 workspace root
    pub fn workspace_root(&self) -> &PathBuf {
        &self.workspace_root
    }
}