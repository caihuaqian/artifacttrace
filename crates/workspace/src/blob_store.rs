//! BlobStore - 文件版本管理
//!
//! 使用 Git blob 存储，追踪 task 下文件版本变化。
//!
//! 存储结构：
//! ```
//! {task_dir}/.at/versions/
//! ├── {path_hash}.jsonl    # 文件版本索引（每个文件一个）
//! └── odb/                  # Git Object Database (loose objects)
//!     └── {blob_id}         # Git blob 文件
//! ```

use std::path::{Path, PathBuf};
use std::fs;
use std::io::Write;
use std::io::Read;

use thiserror::Error;
use sha1::{Sha1, Digest};
use flate2::write::ZlibEncoder;
use flate2::read::ZlibDecoder;
use flate2::Compression;

// Import types from core
use artifacttrace_core::{CommitType, IndexRecord, BlobInfo};

// ============================================================================
// Error Types
// ============================================================================

#[derive(Debug, Error)]
pub enum BlobStoreError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Blob not found: {0}")]
    BlobNotFound(String),

    #[error("Index not found for path: {0}")]
    IndexNotFound(String),
}

pub type BlobStoreResult<T> = std::result::Result<T, BlobStoreError>;

// ============================================================================
// BlobStore
// ============================================================================

/// BlobStore - 文件版本管理器
#[derive(Debug)]
pub struct BlobStore {
    /// 版本目录：{task_dir}/.at/versions
    versions_dir: PathBuf,
    /// odb 目录：{versions_dir}/odb
    odb_dir: PathBuf,
    /// Preview 最大长度
    preview_max_len: usize,
}

impl BlobStore {
    /// Preview 默认长度
    const DEFAULT_PREVIEW_LEN: usize = 200;

    /// 创建 BlobStore
    pub fn new(task_dir: &Path) -> BlobStoreResult<Self> {
        let versions_dir = task_dir.join(".at").join("versions");
        let odb_dir = versions_dir.join("odb");

        // 创建目录
        fs::create_dir_all(&versions_dir)?;
        fs::create_dir_all(&odb_dir)?;

        Ok(Self {
            versions_dir,
            odb_dir,
            preview_max_len: Self::DEFAULT_PREVIEW_LEN,
        })
    }

    /// 设置 preview 最大长度
    pub fn with_preview_max_len(mut self, len: usize) -> Self {
        self.preview_max_len = len;
        self
    }

    /// 计算路径 hash（SHA-1 前8位）
    pub fn path_hash(path: &str) -> String {
        let mut hasher = Sha1::new();
        hasher.update(path.as_bytes());
        let hash = hasher.finalize();
        hex::encode(&hash[..4]) // 前4字节 = 8位 hex
    }

    /// 计算 Git blob hash：blob <size>\0<content>
    pub fn content_hash(content: &[u8]) -> String {
        // Git blob 格式：blob <size>\0<content>
        let header = format!("blob {}\0", content.len());
        let mut hasher = Sha1::new();
        hasher.update(header.as_bytes());
        hasher.update(content);
        let hash = hasher.finalize();
        hex::encode(hash)
    }

    /// 直接计算文件的 Git blob hash
    ///
    /// 适合 read_file 使用，返回 blob_id 和完整内容。
    pub fn compute_file_hash(file_path: &Path) -> BlobStoreResult<(String, Vec<u8>)> {
        let content = fs::read(file_path)?;
        let blob_id = Self::content_hash(&content);
        Ok((blob_id, content))
    }

    /// 检查文件是否已有版本索引
    pub fn has_index(&self, path: &str) -> bool {
        let path_hash = Self::path_hash(path);
        let index_file = self.versions_dir.join(format!("{}.jsonl", path_hash));
        index_file.exists()
    }

    /// 获取索引文件路径
    fn index_file_path(&self, path: &str) -> PathBuf {
        let path_hash = Self::path_hash(path);
        self.versions_dir.join(format!("{}.jsonl", path_hash))
    }

    /// 创建文件索引（第一条 meta）
    pub fn create_index(&self, path: &str) -> BlobStoreResult<String> {
        let path_hash = Self::path_hash(path);
        let index_file = self.index_file_path(path);

        if index_file.exists() {
            return Ok(path_hash);
        }

        // 写入 meta 记录
        let meta = IndexRecord::Meta {
            path: path.to_string(),
            path_hash: path_hash.clone(),
            created_at: chrono::Utc::now().timestamp(),
        };

        let mut file = fs::File::create(&index_file)?;
        file.write_all(serde_json::to_string(&meta)?.as_bytes())?;
        file.write_all(b"\n")?;

        tracing::debug!("Created index for path: {} (hash: {})", path, path_hash);

        Ok(path_hash)
    }

    /// Commit 文件版本（创建 blob + 写索引）
    ///
    /// 如果相同 blob_id 已存在，跳过索引写入（避免重复记录）。
    pub fn commit(
        &self,
        path: &str,
        content: &[u8],
        run_id: &str,
        commit_type: CommitType,
        commit_message: Option<&str>,
    ) -> BlobStoreResult<BlobInfo> {
        // 1. 确保索引存在
        if !self.has_index(path) {
            self.create_index(path)?;
        }

        // 2. 计算 blob_id
        let blob_id = Self::content_hash(content);

        // 3. 检查是否已有此 blob_id 的记录
        if self.has_version_record(path, &blob_id)? {
            tracing::info!(
                "Blob {} already recorded for {}, skipping index write",
                blob_id, path
            );
            // Blob 可能已存在，但还是要确保写入（以防 blob 文件被删除）
            self.write_blob(&blob_id, content)?;

            let preview = self.generate_preview(content);
            return Ok(BlobInfo {
                blob_id,
                size: content.len(),
                preview,
            });
        }

        // 4. 写入 blob（如果不存在）
        self.write_blob(&blob_id, content)?;

        // 5. 写入索引记录
        self.append_index_record(path, &blob_id, run_id, commit_type, commit_message)?;

        // 6. 生成 preview
        let preview = self.generate_preview(content);

        tracing::info!(
            "Commit version for {}: blob_id={}, size={}, commit_by={:?}",
            path, blob_id, content.len(), commit_type
        );

        Ok(BlobInfo {
            blob_id,
            size: content.len(),
            preview,
        })
    }

    /// 检查索引中是否已有此 blob_id 的记录
    fn has_version_record(&self, path: &str, blob_id: &str) -> BlobStoreResult<bool> {
        let index_file = self.index_file_path(path);

        if !index_file.exists() {
            return Ok(false);
        }

        let content = fs::read_to_string(&index_file)?;

        for line in content.lines() {
            if line.is_empty() {
                continue;
            }

            if let Ok(record) = serde_json::from_str::<IndexRecord>(line) {
                if let IndexRecord::Version { blob_id: existing_id, .. } = record {
                    if existing_id == blob_id {
                        return Ok(true);
                    }
                }
            }
        }

        Ok(false)
    }

    /// 写入 blob 到 odb（如果不存在）
    fn write_blob(&self, blob_id: &str, content: &[u8]) -> BlobStoreResult<()> {
        let blob_file = self.odb_dir.join(blob_id);

        // 已存在则跳过
        if blob_file.exists() {
            tracing::debug!("Blob {} already exists, skipping", blob_id);
            return Ok(());
        }

        // Git loose object 格式：blob <size>\0<content> 然后 zlib compress
        let header = format!("blob {}\0", content.len());
        let raw_data = [header.as_bytes(), content].concat();

        // zlib 压缩
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&raw_data)?;
        let compressed = encoder.finish()?;

        tracing::debug!("Written blob {} ({} bytes raw, {} bytes compressed)", blob_id, content.len(), compressed.len());

        fs::write(&blob_file, compressed)?;

        Ok(())
    }

    /// 追加索引记录
    fn append_index_record(
        &self,
        path: &str,
        blob_id: &str,
        run_id: &str,
        commit_type: CommitType,
        commit_message: Option<&str>,
    ) -> BlobStoreResult<()> {
        let index_file = self.index_file_path(path);

        let record = IndexRecord::Version {
            blob_id: blob_id.to_string(),
            run_id: run_id.to_string(),
            timestamp: chrono::Utc::now().timestamp(),
            commit_type,
            commit_message: commit_message.map(|s| s.to_string()),
        };

        tracing::info!(
            "[BlobStore] append_index_record: path={}, blob_id={}, run_id={}, commit_type={}, commit_message={:?}",
            path, blob_id, run_id, commit_type, commit_message
        );

        let json_str = serde_json::to_string(&record)?;
        tracing::info!("[BlobStore] index record JSON: {}", json_str);

        let mut file = fs::File::options()
            .append(true)
            .open(&index_file)?;
        file.write_all(json_str.as_bytes())?;
        file.write_all(b"\n")?;

        Ok(())
    }

    /// 记录删除事件（delete_file 或 move_file 源文件）
    pub fn record_delete(
        &self,
        path: &str,
        run_id: &str,
        commit_message: Option<&str>,
    ) -> BlobStoreResult<()> {
        // 确保索引存在（如果没有则创建空的）
        if !self.has_index(path) {
            self.create_index(path)?;
        }

        let index_file = self.index_file_path(path);

        let record = IndexRecord::Delete {
            run_id: run_id.to_string(),
            timestamp: chrono::Utc::now().timestamp(),
            commit_message: commit_message.map(|s| s.to_string()),
        };

        let mut file = fs::File::options()
            .append(true)
            .open(&index_file)?;
        file.write_all(serde_json::to_string(&record)?.as_bytes())?;
        file.write_all(b"\n")?;

        Ok(())
    }

    /// 通过 blob_id 获取内容
    pub fn get_content(&self, blob_id: &str) -> BlobStoreResult<Vec<u8>> {
        let blob_file = self.odb_dir.join(blob_id);

        if !blob_file.exists() {
            return Err(BlobStoreError::BlobNotFound(blob_id.to_string()));
        }

        // 读取并解压
        let compressed = fs::read(&blob_file)?;
        let mut decoder = ZlibDecoder::new(&compressed[..]);
        let mut raw_data = Vec::new();
        decoder.read_to_end(&mut raw_data)?;

        // 解析 Git blob 格式：blob <size>\0<content>
        // 找到 \0 分隔符
        let null_pos = raw_data.iter().position(|&b| b == 0)
            .ok_or_else(|| BlobStoreError::BlobNotFound(blob_id.to_string()))?;

        // 验证 header
        let header = &raw_data[..null_pos];
        if !header.starts_with(b"blob ") {
            return Err(BlobStoreError::BlobNotFound(blob_id.to_string()));
        }

        // 返回 content 部分
        let content = &raw_data[null_pos + 1..];
        Ok(content.to_vec())
    }

    /// 获取文件最新版本的 blob_id
    pub fn get_latest_blob_id(&self, path: &str) -> BlobStoreResult<Option<String>> {
        if !self.has_index(path) {
            return Ok(None);
        }

        let index_file = self.index_file_path(path);
        let content = fs::read_to_string(&index_file)?;

        // 遍历所有记录，找到最后一条 Version
        let mut latest_blob_id: Option<String> = None;

        for line in content.lines() {
            if line.is_empty() {
                continue;
            }

            if let Ok(record) = serde_json::from_str::<IndexRecord>(line) {
                if let IndexRecord::Version { blob_id, .. } = record {
                    latest_blob_id = Some(blob_id);
                }
            }
        }

        Ok(latest_blob_id)
    }

    /// 获取文件的所有版本记录
    pub fn get_versions(&self, path: &str) -> BlobStoreResult<Vec<IndexRecord>> {
        if !self.has_index(path) {
            return Ok(Vec::new());
        }

        let index_file = self.index_file_path(path);
        let content = fs::read_to_string(&index_file)?;

        let mut records = Vec::new();

        for line in content.lines() {
            if line.is_empty() {
                continue;
            }

            if let Ok(record) = serde_json::from_str::<IndexRecord>(line) {
                records.push(record);
            }
        }

        Ok(records)
    }

    /// 生成 preview
    fn generate_preview(&self, content: &[u8]) -> String {
        // 尝试转为字符串
        let text = String::from_utf8_lossy(content);

        // 截取前 N 字符
        let preview: String = text.chars().take(self.preview_max_len).collect();

        if preview.len() < text.len() {
            format!("{}...", preview)
        } else {
            preview
        }
    }

    /// 获取版本目录路径
    pub fn versions_dir(&self) -> &Path {
        &self.versions_dir
    }
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_path_hash() {
        // 固定路径应该产生固定 hash
        let hash1 = BlobStore::path_hash("TODO.md");
        let hash2 = BlobStore::path_hash("TODO.md");
        assert_eq!(hash1, hash2);

        // 不同路径产生不同 hash
        let hash3 = BlobStore::path_hash("README.md");
        assert_ne!(hash1, hash3);

        // 8 位 hex
        assert_eq!(hash1.len(), 8);
    }

    #[test]
    fn test_content_hash() {
        // Git blob hash 格式
        let content = b"hello world";
        let hash = BlobStore::content_hash(content);

        // 应该是 40 位 SHA-1 hex
        assert_eq!(hash.len(), 40);

        // 相同内容产生相同 hash
        let hash2 = BlobStore::content_hash(content);
        assert_eq!(hash, hash2);
    }

    #[test]
    fn test_blob_store_basic() {
        let temp_dir = TempDir::new().unwrap();
        let store = BlobStore::new(temp_dir.path()).unwrap();

        // 创建索引
        let path_hash = store.create_index("TODO.md").unwrap();
        assert_eq!(path_hash.len(), 8);
        assert!(store.has_index("TODO.md"));

        // Commit 版本
        let content = b"# TODO\n- Task 1\n- Task 2";
        let info = store.commit(
            "TODO.md",
            content,
            "run_test",
            CommitType::Write,
            Some("test commit"),
        ).unwrap();

        assert!(!info.blob_id.is_empty());
        assert_eq!(info.size, content.len());

        // 获取内容
        let retrieved = store.get_content(&info.blob_id).unwrap();
        assert_eq!(retrieved, content);

        // 获取最新 blob_id
        let latest = store.get_latest_blob_id("TODO.md").unwrap();
        assert_eq!(latest, Some(info.blob_id));
    }

    #[test]
    fn test_multiple_versions() {
        let temp_dir = TempDir::new().unwrap();
        let store = BlobStore::new(temp_dir.path()).unwrap();

        // Commit 多个版本
        let v1 = store.commit("TODO.md", b"version 1", "run_1", CommitType::Write, None).unwrap();
        let v2 = store.commit("TODO.md", b"version 2", "run_2", CommitType::Patch, None).unwrap();
        let v3 = store.commit("TODO.md", b"version 3", "run_3", CommitType::Write, None).unwrap();

        // 不同版本不同 blob_id
        assert_ne!(v1.blob_id, v2.blob_id);
        assert_ne!(v2.blob_id, v3.blob_id);

        // 最新版本是 v3
        let latest = store.get_latest_blob_id("TODO.md").unwrap();
        assert_eq!(latest, Some(v3.blob_id));

        // 可以获取所有版本
        let versions = store.get_versions("TODO.md").unwrap();
        assert_eq!(versions.len(), 4); // meta + 3 versions
    }
}