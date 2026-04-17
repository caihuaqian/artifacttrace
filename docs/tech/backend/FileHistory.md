# FileHistory.md - 文件历史版本机制

## 概述

ArtifactTrace 支持文件历史版本追踪，每次 Run 完成时保存文件快照（blob），允许查看和恢复历史版本。

---

## 版本存储位置

```
workspace/
├── tasks/
│   └── MM-DD-task/
│       └── .at/
│           ├── run/
│           │   └── run_XXX/
│           │       └── run.yaml  ← 包含 version_commit 信息
│           └── blobs/
│               └── {blob_id}     ← 文件内容快照
```

---

## Blob 结构

### Blob ID 生成

Blob ID 使用内容哈希生成：

```rust
fn compute_blob_id(content: &str) -> String {
    use sha2::{Sha256, Digest};
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    let result = hasher.finalize();
    format!("{:x}", result)
}
```

### Blob 存储

```rust
pub fn save_blob(task_dir: &Path, content: &str) -> Result<String> {
    let blob_id = compute_blob_id(content);
    let blobs_dir = task_dir.join(".at").join("blobs");
    
    // 检查是否已存在（避免重复存储）
    let blob_path = blobs_dir.join(&blob_id);
    if blob_path.exists() {
        return Ok(blob_id);
    }
    
    // 写入 blob
    std::fs::write(&blob_path, content)?;
    Ok(blob_id)
}
```

---

## Version API

### fileVersionsList

获取文件的历史版本列表。

**请求**（HTTP）：

```http
GET /api/tasks/{taskId}/files/{filePath}/versions
```

**响应**：

```typescript
{
  versions: Array<{
    blob_id: string;       // Blob ID
    run_id: string;        // 对应的 Run ID
    type?: string;         // "baseline" | "patch" | "run_complete"
    timestamp: number;     // 时间戳
    timestamp_str: string; // 时间字符串
    user_message?: string; // Run 的用户输入摘要
  }>
}
```

### fileVersionGet

获取特定版本的内容。

**请求**：

```http
GET /api/tasks/{taskId}/files/{filePath}/versions/{blobId}
```

**响应**：

```typescript
{
  blob_id: string;
  run_id: string;
  type?: string;
  content: string;        // 文件内容
  timestamp: number;
}
```

### fileVersionRestore

恢复到特定版本。

**请求**：

```http
POST /api/tasks/{taskId}/files/{filePath}/restore/{runId}
```

**响应**：

```typescript
{
  success: boolean;
  message: string;
}
```

### fileVersionDelete

删除特定版本。

**请求**：

```http
DELETE /api/tasks/{taskId}/files/{filePath}/versions/{blobId}
```

**响应**：

```typescript
{
  success: boolean;
  message: string;
}
```

---

## 版本类型

| 类型 | 说明 |
|------|------|
| `baseline` | Run 开始时的文件状态 |
| `patch` | Run 过程中的修改记录 |
| `run_complete` | Run 完成时的最终状态 |

---

## 版本记录时机

### 1. Run 开始时

```rust
// 在 run_started 处理中
fn save_baseline_versions(task_dir: &Path, run_id: &str) {
    // 遍历 Task 目录中的所有文件
    for file in list_task_files(task_dir) {
        let content = std::fs::read_to_string(&file)?;
        let blob_id = save_blob(task_dir, &content)?;
        
        // 记录版本关联
        record_version(task_dir, &file, &blob_id, run_id, "baseline");
    }
}
```

### 2. 工具执行后

```rust
// 在 write_file / apply_patch 工具完成后
fn on_file_modified(task_dir: &Path, run_id: &str, file_path: &str) {
    let content = std::fs::read_to_string(&file_path)?;
    let blob_id = save_blob(task_dir, &content)?;
    
    record_version(task_dir, file_path, &blob_id, run_id, "patch");
}
```

### 3. Run 完成时

```rust
// 在 run_completed 处理中
fn save_final_versions(task_dir: &Path, run_id: &str) {
    // 遍历本次 Run 修改的文件
    for file_path in get_modified_files(run_id) {
        let content = std::fs::read_to_string(&file_path)?;
        let blob_id = save_blob(task_dir, &content)?;
        
        record_version(task_dir, &file_path, &blob_id, run_id, "run_complete");
    }
}
```

---

## 前端集成

### VersionHistoryTab

前端通过 `VersionHistoryInfo` 打开版本历史 Tab：

```typescript
interface VersionHistoryInfo {
  leftBlobId: string;       // 左侧版本 blob_id
  rightBlobId: string | null;  // 右侧版本（null = 单视图）
}

// editorStore.ts
openVersionHistoryTab: (filePath: string, fileName: string, fileType: FileType) => {
  // 创建 Tab
  const tab: Tab = {
    fileId: `version-history-${filePath}`,
    fileName: `${fileName} (版本历史)`,
    filePath,
    fileType,
    isVersionHistoryTab: true,
    versionHistoryInfo: {
      leftBlobId: '',  // 初始为空，等待加载
      rightBlobId: null,
    },
    isUnsaved: false,
    isActive: true,
    loadedAt: 0,
  };
  
  // 添加 tabs
  set((state) => ({
    tabs: [...state.tabs, tab],
    activeTabId: tab.fileId,
  }));
}
```

### 版本选择下拉框

```typescript
// VersionSelector.tsx
const versions = await fileVersionsList(taskId, filePath);

<Select
  value={selectedBlobId}
  onChange={(blobId) => {
    // 加载版本内容
    const version = await fileVersionGet(taskId, filePath, blobId);
    setLeftContent(version.content);
  }}
>
  {versions.map(v => (
    <Option key={v.blob_id} value={v.blob_id}>
      {v.timestamp_str} - {v.user_message || '无消息'}
    </Option>
  ))}
</Select>
```

---

## Diff 比较

当 `rightBlobId` 不为 null 时，显示两个版本的 Diff：

```typescript
// 使用 Monaco Editor 的 diffEditor
<MonacoEditor
  original={leftContent}
  modified={rightContent}
  options={{ renderSideBySide: true }}
/>
```

---

## 存储优化

### Blob 去重

相同内容只存储一次（通过 blob_id 哈希）：

```rust
// 检查是否已存在
if blob_path.exists() {
    return Ok(blob_id);  // 不重复写入
}
```

### 版本关联存储

版本关联信息存储在 `run.yaml` 中：

```yaml
# run.yaml
id: run_20260417_xxx
status: completed
versions:
  - path: src/main.ts
    blob_id: abc123
    type: baseline
  - path: src/main.ts
    blob_id: def456
    type: run_complete
```

---

## 注意事项

1. **大文件处理**：超过 1MB 的文件不保存历史版本
2. **二进制文件**：不保存 blob（仅记录路径）
3. **清理机制**：删除 Run 时可选择保留或删除 blob
4. **存储空间**：长期运行的 Task 可能积累大量 blob