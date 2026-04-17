# fileApi.md - File API

## 概述

File API 提供文件的读写、删除、信息查询等功能。通过 HTTP 调用。

---

## API 列表

| API | 方法 | 说明 |
|-----|------|------|
| `/api/files/{taskId}/{path}` | GET | 读取文件 |
| `/api/files/{taskId}/{path}` | PUT | 写入文件 |
| `/api/files/{taskId}/{path}` | DELETE | 删除文件 |
| `/api/files/{taskId}/{path}` | HEAD | 获取文件信息 |
| `/api/tasks/{taskId}/files/{path}/check_external` | GET | 检查外部修改 |

---

## fileRead

读取文件内容。

### 请求

```
GET /api/files/{taskId}/{path}
```

### 参数说明

| 参数 | 说明 |
|------|------|
| `taskId` | 任务 ID |
| `path` | 文件路径（相对路径） |

### 响应

```
Content-Type: text/plain
Content-Length: 1024

文件内容...
```

### 示例

```typescript
const content = await fileRead("04-17-mytask", "outputs/api.md");
```

---

## fileWrite

写入文件内容。

### 请求

```
PUT /api/files/{taskId}/{path}
Content-Type: application/json

文件内容
```

### 响应

```json
{
  "success": true,
  "size": 1024
}
```

### 示例

```typescript
const result = await fileWrite("04-17-mytask", "outputs/api.md", "新内容");
// { success: true, size: 11 }
```

---

## fileWriteWithProgress

带进度回调的文件写入。

### 参数

| 参数 | 说明 |
|------|------|
| `taskId` | 任务 ID |
| `path` | 文件路径 |
| `content` | 文件内容 |
| `onProgress` | 进度回调 `(loaded, total) => void` |

### 示例

```typescript
await fileWriteWithProgress("04-17-mytask", "large-file.txt", content, (loaded, total) => {
  console.log(`进度: ${loaded}/${total}`);
});
```

---

## fileDelete

删除文件。

### 请求

```
DELETE /api/files/{taskId}/{path}
```

### 响应

```json
{
  "success": true
}
```

### 示例

```typescript
await fileDelete("04-17-mytask", "outputs/temp.txt");
```

---

## fileInfo

获取文件信息（HEAD 请求）。

### 请求

```
HEAD /api/files/{taskId}/{path}
```

### 响应 Headers

| Header | 说明 |
|--------|------|
| `Content-Length` | 文件大小（字节） |
| `Content-Type` | 文件类型 |
| `Last-Modified` | 最后修改时间 |

### 示例

```typescript
const info = await fileInfo("04-17-mytask", "outputs/api.md");
// { size: 1024, type: "text/plain", lastModified: "Wed, 17 Apr 2026 10:00:00 GMT" }
```

---

## fileCheckExternal

检查文件是否有外部修改（非 Agent 修改）。

### 请求

```
GET /api/tasks/{taskId}/files/{path}/check_external
```

### 响应

```json
{
  "has_external_change": true,
  "run_id": "run_001",
  "old_content": "原始内容"
}
```

### 说明

当用户在编辑器中修改文件，而文件也被 Agent（或其他来源）修改时，需要检查外部修改。

---

## 前端调用示例

```typescript
// 读取文件
const content = await fileRead(taskId, filePath);

// 写入文件
await fileWrite(taskId, filePath, newContent);

// 删除文件
await fileDelete(taskId, filePath);

// 获取信息
const info = await fileInfo(taskId, filePath);

// 检查外部修改
const check = await fileCheckExternal(taskId, filePath);
```

---

## 注意事项

1. **路径编码**：路径中的特殊字符需要 URL 编码
2. **文件大小限制**：大文件写入使用 `fileWriteWithProgress`
3. **外部修改检测**：用于解决并发修改冲突
4. **HTTP 方式**：文件操作使用 HTTP 而非 WebSocket