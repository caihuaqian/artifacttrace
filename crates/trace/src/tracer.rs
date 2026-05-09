//! Tracer 实现

use std::path::PathBuf;
use tokio::sync::Mutex;
use artifacttrace_core::TraceEvent;

/// Tracer trait
#[async_trait::async_trait]
pub trait Tracer: Send + Sync {
    async fn append(&self, event: &TraceEvent) -> Result<(), crate::error::TraceError>;
    async fn read_all(&self) -> Result<Vec<TraceEvent>, crate::error::TraceError>;
}

/// 文件 Tracer
pub struct FileTracer {
    path: PathBuf,
    lock: Mutex<()>,
}

impl FileTracer {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            lock: Mutex::new(()),
        }
    }

    /// 获取 trace 文件路径
    pub fn path(&self) -> &PathBuf {
        &self.path
    }
}

#[async_trait::async_trait]
impl Tracer for FileTracer {
    async fn append(&self, event: &TraceEvent) -> Result<(), crate::error::TraceError> {
        let _guard = self.lock.lock().await;

        let line = serde_json::to_string(event)?;

        // 使用 tokio 异步文件操作
        let path = self.path.clone();
        tokio::task::spawn_blocking(move || {
            use std::fs::OpenOptions;
            use std::io::Write;

            // 确保父目录存在
            if let Some(parent) = path.parent() {
                if !parent.exists() {
                    std::fs::create_dir_all(parent)?;
                }
            }

            let mut file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)?;
            writeln!(file, "{}", line)?;
            file.flush()?;
            Ok::<_, std::io::Error>(())
        })
        .await??;

        Ok(())
    }

    async fn read_all(&self) -> Result<Vec<TraceEvent>, crate::error::TraceError> {
        let _guard = self.lock.lock().await;

        if !self.path.exists() {
            return Ok(Vec::new());
        }

        let path = self.path.clone();
        let events = tokio::task::spawn_blocking(move || {
            use std::fs::File;
            use std::io::{BufRead, BufReader};

            let file = File::open(&path)?;
            let reader = BufReader::new(file);
            let mut items = Vec::new();

            for line in reader.lines() {
                let line = line?;
                if line.trim().is_empty() { continue; }
                let item: TraceEvent = serde_json::from_str(&line)?;
                items.push(item);
            }

            Ok::<_, crate::error::TraceError>(items)
        })
        .await??;

        Ok(events)
    }
}