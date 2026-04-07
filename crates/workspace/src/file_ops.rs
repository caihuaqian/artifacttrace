//! 文件读写操作

use std::path::Path;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use serde::de::DeserializeOwned;
use serde::Serialize;

/// 文件读取器
pub struct FileReader;

impl FileReader {
    /// 读取文本文件
    pub fn read_text(&self, path: &Path) -> Result<String, crate::error::WorkspaceError> {
        fs::read_to_string(path)
            .map_err(|e| crate::error::WorkspaceError::Io(e))
    }

    /// 读取二进制文件
    pub fn read_bytes(&self, path: &Path) -> Result<Vec<u8>, crate::error::WorkspaceError> {
        fs::read(path)
            .map_err(|e| crate::error::WorkspaceError::Io(e))
    }

    /// 读取 YAML 并解析
    pub fn read_yaml<T: DeserializeOwned>(&self, path: &Path) -> Result<T, crate::error::WorkspaceError> {
        let content = self.read_text(path)?;
        serde_yaml::from_str(&content)
            .map_err(|e| crate::error::WorkspaceError::ParseError(e.to_string()))
    }

    /// 读取 JSON 并解析
    pub fn read_json<T: DeserializeOwned>(&self, path: &Path) -> Result<T, crate::error::WorkspaceError> {
        let content = self.read_text(path)?;
        serde_json::from_str(&content)
            .map_err(|e| crate::error::WorkspaceError::ParseError(e.to_string()))
    }

    /// 读取 JSON Lines
    pub fn read_jsonl<T: DeserializeOwned>(&self, path: &Path) -> Result<Vec<T>, crate::error::WorkspaceError> {
        let file = File::open(path)?;
        let reader = BufReader::new(file);
        let mut items = Vec::new();
        for line in reader.lines() {
            let line = line?;
            if line.trim().is_empty() { continue; }
            let item: T = serde_json::from_str(&line)
                .map_err(|e| crate::error::WorkspaceError::ParseError(e.to_string()))?;
            items.push(item);
        }
        Ok(items)
    }
}

/// 文件写入结果
#[derive(Debug, Clone)]
pub struct WriteResult {
    pub bytes_written: usize,
    pub content_hash: Option<String>,
}

/// 文件写入器
pub struct FileWriter;

impl FileWriter {
    /// 写入文本文件（原子操作）
    pub fn write_text(&self, path: &Path, content: &str) -> Result<WriteResult, crate::error::WorkspaceError> {
        // 确保父目录存在
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        // 写入临时文件
        let temp_path = path.with_extension("tmp");
        fs::write(&temp_path, content)?;

        // 原子重命名
        fs::rename(&temp_path, path)?;

        // 计算内容指纹
        let hash = self.compute_hash(content.as_bytes());

        Ok(WriteResult {
            bytes_written: content.len(),
            content_hash: Some(hash),
        })
    }

    /// 写入 YAML
    pub fn write_yaml<T: Serialize>(&self, path: &Path, data: &T) -> Result<WriteResult, crate::error::WorkspaceError> {
        let content = serde_yaml::to_string(data)
            .map_err(|e| crate::error::WorkspaceError::SerializeError(e.to_string()))?;
        self.write_text(path, &content)
    }

    /// 写入 JSON（格式化）
    pub fn write_json<T: Serialize>(&self, path: &Path, data: &T) -> Result<WriteResult, crate::error::WorkspaceError> {
        let content = serde_json::to_string_pretty(data)
            .map_err(|e| crate::error::WorkspaceError::SerializeError(e.to_string()))?;
        self.write_text(path, &content)
    }

    /// 追加到 JSON Lines 文件
    pub fn append_jsonl<T: Serialize>(&self, path: &Path, item: &T) -> Result<(), crate::error::WorkspaceError> {
        let line = serde_json::to_string(item)
            .map_err(|e| crate::error::WorkspaceError::SerializeError(e.to_string()))?;

        // 确保父目录存在
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;

        writeln!(file, "{}", line)?;
        file.flush()?;

        Ok(())
    }

    /// 计算内容哈希
    fn compute_hash(&self, content: &[u8]) -> String {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};

        let mut hasher = DefaultHasher::new();
        content.hash(&mut hasher);
        format!("hash:{:016x}", hasher.finish())
    }
}