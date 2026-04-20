# versionApi.md - File Version API

## 概述

Version API 提供文件历史版本管理，包括版本列表、获取、恢复、删除等功能。通过 HTTP 调用。

---

## 版本机制

### 版本类型

| type | 说明 |
|------|------|
| `baseline` | 基线版本（初始版本） |
| `patch` | 补丁版本（增量修改） |
| `run_complete` | Run 完成时的快照 |

### Blob 存储

每个版本存储为 Blob：

- `blob_id`：唯一标识
- 存储 in `.at/blobs/` 目录
- 支持内容压缩

---

## API 列表

| API | 方法 | 说明 |
|-----|------|------|
| `/api/tasks/{taskId}/files/{path}/versions` | GET | 获取版本列表 |
| `/api/tasks/{taskId}/files/{path}/versions/{blobId}` | GET | 获取版本内容 |
| `/api/tasks/{taskId}/files/{path}/restore/{runId}` | POST | 恢复到指定版本 |
| `/api/tasks/{taskId}/files/{path}/versions/{blobId}` | DELETE | 删除版本 |

---

## fileVersionsList

获取文件历史版本列表。

### 请求

```
GET /api/tasks/{taskId}/files/{path}/versions
```

### 响应

```json
{
  "versions": [
    {
      "blob_id": "abc123",
      "run_id": "run_001",
      "type": "baseline",
      "timestamp": 1234567890,
      "timestamp_str": "2026-04-17T10:00:00Z",
      "user_message": "初始创建"
    },
    {
      "blob_id": "def456",
      "run_id": "run_002",
      "type": "run_complete",
      "timestamp": 1234567900,
      "timestamp_str": "2026-04-17T10:10:00Z",
      "user_message": "完成分析任务"
    }
  ]
}
```

---

## fileVersionGet

获取特定版本的内容。

### 请求

```
GET /api/tasks/{taskId}/files/{path}/versions/{blobId}
```

### 响应

```json
{
  "blob_id": "abc123",
  "run_id": "run_001",
  "type": "baseline",
  "content": "文件内容...",
  "timestamp": 1234567890
}
```

---

## fileVersionRestore

恢复文件到指定版本。

### 请求

```
POST /api/tasks/{taskId}/files/{path}/restore/{blobId}
```

### 说明

通过 `runId` 指定恢复到哪个 Run 完成时的版本。

### 响应

```json
{
  "success": true,
  "message": "File restored to version from run_001"
}
```

---

## fileVersionDelete

删除特定版本。

### 请求

```
DELETE /api/tasks/{taskId}/files/{path}/versions/{blobId}
```

### 响应

```json
{
  "success": true,
  "message": "Version deleted"
}
```

---

## 数据结构

### FileVersion

```typescript
interface FileVersion {
  blob_id: string;
  run_id: string;
  type?: string;
  timestamp: number;
  timestamp_str: string;
  user_message?: string;
}
```

### FileVersionContent

```typescript
interface FileVersionContent {
  blob_id: string;
  run_id: string;
  type?: string;
  content: string;
  timestamp: number;
}
```

---

## 前端调用示例

```typescript
// 获取版本列表
const versions = await fileVersionsList(taskId, filePath);

// 获取版本内容
const content = await fileVersionGet(taskId, filePath, "abc123");

// 恢复版本
await fileVersionRestore(taskId, filePath, "run_001");

// 删除版本
await fileVersionDelete(taskId, filePath, "abc123");
```

---

## 版本创建时机

| 时机 | type | 说明 |
|------|------|------|
| 文件首次创建 | `baseline` | 基线版本 |
| Run 执行修改 | `patch` | 增量修改 |
| Run 完成 | `run_complete` | 完成时快照 |
| 用户手动保存 | `user_save` | 用户保存版本 |

---

## 注意事项

1. **版本保留**：历史版本默认保留，可手动删除
2. **恢复操作**：恢复会创建新版本，不删除当前版本
3. **路径编码**：路径中的特殊字符需要 URL 编码
4. **Blob ID**：唯一标识版本内容，用于获取内容