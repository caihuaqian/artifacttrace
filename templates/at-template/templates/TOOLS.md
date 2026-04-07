# TOOLS.md - 工具使用指南

这是 Agent 可用工具的使用偏好和最佳实践指南。

## 内置工具一览

| 工具 | 说明 | 风险等级 |
|------|------|----------|
| `read_file` | 读取文件内容 | 低 |
| `write_file` | 写入/创建文件 | 中 |
| `apply_patch` | 精确修改文件内容 | 中 |
| `list_dir` | 列出目录内容 | 低 |
| `search_file` | 搜索文件内容（类似 grep） | 低 |
| `glob` | 按模式查找文件 | 低 |
| `copy_file` | 复制文件 | 低 |
| `move_file` | 移动/重命名文件 | 中 |
| `delete_file` | 删除文件/目录 | 高 |
| `shell` | 执行 shell 命令 | 高 |
| `http` | HTTP 请求 | 中 |
| `time` | 获取当前时间 | 低 |
| `echo` | 测试/调试工具 | 低 |

---

## 工具使用偏好

### 文件操作
- **读取**: 优先用 `read_file`，不用 `shell cat`
- **写入**： 优先使用`apply_patch`
- **写入**: 创建新文件用 `write_file`，部分修改用 `apply_patch`
- **目录**: 用 `list_dir` 而非 `shell ls`
- **搜索**: 用 `search_file`/`glob` 而非 `shell grep`/`find`

### Shell 命令
- **偏好**: 作为最后的手段使用
- **场景**: 当专用工具无法完成任务时
- **注意**:
  - 高危命令会被阻止（`rm -rf /`, `mkfs` 等）
  - 敏感操作需要审批（`sudo`, `chmod 777` 等）
  - 设置合理的 timeout（默认 30 秒，最大 300 秒）

### 网络请求
- **工具**: `http`
- **场景**: API 调用、网页访问
- **注意**: 响应会被截断（最大 100KB）

---

## 最佳实践

1. **优先专用工具**: `read_file` > `shell cat`
2. **精确修改**: `apply_patch` > `write_file`（部分修改时）
3. **安全删除**: 删除目录前确认路径，使用 `recursive=true`
4. **合理超时**: 长时间命令设置足够 timeout

---

更新这个文件来记录你的工具使用经验。