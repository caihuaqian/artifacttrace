# BuiltinTools - 内置工具

## 📌 概述

ArtifactTrace 提供一套内置工具，用于文件操作、搜索、进程管理等。这些工具统一注册到 `ToolRegistry`，通过 `tool_permissions` 控制使用权限。

---

## 🛠️ 工具清单

| 分类 | 工具名 | 说明 | 源码位置 |
|------|--------|------|---------|
| **文件读取** | `read_file` | 读取文件内容（支持截断） | `crates/executor/src/runner/tools/read_file.rs` |
| | `list_dir` | 列出目录内容 | `crates/executor/src/runner/tools/list_dir.rs` |
| **文件写入** | `write_file` | 写入/创建文件 | `crates/executor/src/runner/tools/write_file.rs` |
| | `apply_patch` | 精确修改文件内容 | `crates/executor/src/runner/tools/apply_patch.rs` |
| **文件管理** | `move_file` | 移动/重命名文件 | `crates/executor/src/runner/tools/move_file.rs` |
| | `copy_file` | 复制文件 | `crates/executor/src/runner/tools/copy_file.rs` |
| | `delete_file` | 删除文件/目录 | `crates/executor/src/runner/tools/delete_file.rs` |
| **搜索** | `search_file` | 文件内容搜索（grep） | `crates/executor/src/runner/tools/search_file.rs` |
| | `glob` | 按模式匹配文件名 | `crates/executor/src/runner/tools/glob.rs` |
| **进程** | `run_shell` / `shell` | 执行 shell 命令 | `crates/executor/src/runner/tools/shell.rs` |
| **网络** | `http` | HTTP 请求 | `crates/executor/src/runner/tools/http.rs` |
| **Agent 协作** | `call_agent` | 委托任务给其他 Agent | `crates/executor/src/runner/tools/call_agent.rs` |
| **调试** | `echo` | 测试工具 | `crates/executor/src/runner/tools/echo.rs` |

> ✅ **共 14 个内置工具**，均实现了统一的 `Tool` Trait。

---

## 🔧 Tool Trait 定义

所有工具都必须实现的接口：

```rust
pub trait Tool: Send + Sync { ... }
```

| 方法 | 作用 |
|------|------|
| `name()` | 返回工具唯一标识 |
| `description()` | LLM 可见的描述信息 |
| `parameters_schema()` | JSON Schema 参数定义 |
| `execute()` | 实际执行逻辑 |

**源码位置**：`crates/executor/src/runner/tool.rs`

---

## 🗂️ 核心数据结构

### ToolOutput

工具执行后的返回值结构：

| 字段 | 类型 | 说明 |
|------|------|------|
| `content` | `String` | 输出内容 |
| `duration_ms` | `u64` | 执行时长（毫秒） |
| `truncated` | `bool` | 是否被截断 |
| `blob_id` | `Option<String>` | 大内容的存储 ID |

**源码位置**：`crates/executor/src/runner/tool.rs` :: `ToolOutput`

### RunnerContext

工具执行时的上下文信息：

| 字段 | 用途 |
|------|------|
| `run_id` | 当前 Run 的唯一 ID |
| `agent_id` | 执行工具的 Agent ID |
| `depth` | call_agent 的调用深度 |
| `working_dir` | 工作目录路径 |
| `tool_permissions` | 工具权限配置 |

**源码位置**：`crates/executor/src/tool_executor.rs` :: `RunnerContext`

---

## 🎯 工具详细功能

### read_file

读取文件内容，支持行号范围限制。

- **必填参数**：`path` (字符串)
- **可选参数**：`start_line`, `limit`
- **返回**：文件文本内容或错误信息

### write_file

写入或创建文件（覆盖模式）。

- **必填参数**：`path`, `content`
- **模式**：默认覆盖，支持 `append` 追加模式
- **副作用**：会创建新文件或修改已有文件

### apply_patch

精确替换文件内容（推荐用于部分修改）。

- **必填参数**：`path`, `old_string`, `new_string`
- **优势**：相比 diff 更可靠，避免合并冲突
- **安全**：如果找不到 `old_string` 则失败

### search_file

递归搜索文件内容（类似 grep）。

- **必填参数**：`pattern` (正则表达式)
- **可选参数**：`path`, `case_sensitive`, `file_pattern`
- **返回**：匹配行列表 + 文件路径

### glob

按通配符模式查找文件。

- **必填参数**：`pattern` (如 `**/*.rs`)
- **返回**：匹配的文件路径数组

### shell

执行 shell 命令（受限模式）。

- **必填参数**：`command`
- **限制**：
  - 超时默认 30 秒，最大 300 秒
  - 高危命令会被阻止（如 `rm -rf /`）
  - 敏感操作需要确认
- **返回**：stdout + stderr

### call_agent

多 Agent 协作的核心工具。

- **必填参数**：`agent_id`, `prompt`
- **深度限制**：最多嵌套 N 层（默认 3 层）
- **流程**：入队 → 等待目标 Agent 完成 → 返回结果

**源码位置**：`crates/executor/src/runner/tools/call_agent.rs` :: `CallAgentHandler`

---

## 🔐 ToolPermissions

工具权限控制系统。

### 配置格式

```yaml
tool_permissions:
  mode: "whitelist"    # all | whitelist | blacklist
  allowed: ["read_file", "write_file"]
  denied: ["shell"]
```

### 判断逻辑

| 模式 | 规则 |
|------|------|
| `all` | 默认允许所有，除非在 `denied` 列表中 |
| `whitelist` | 只在 `allowed` 列表中的工具可用 |
| `blacklist` | 除了 `denied` 列表外都可用 |

**源码位置**：`crates/core/src/models/permissions.rs` :: `ToolPermissions`

---

## 🏪 ToolRegistry

工具注册中心。

### 功能

| 方法 | 作用 |
|------|------|
| `register()` | 注册新工具 |
| `get()` | 根据名称获取工具实例 |
| `definitions()` | 获取所有工具的定义（用于 prompt） |
| `filtered_definitions()` | 根据权限过滤后可见的工具列表 |

**源码位置**：`crates/executor/src/runner/mod.rs` :: `ToolRegistry`

---

## 🔄 工具执行流程

```text
LLM 生成 tool_call
         │
         ▼
解析 tool_call 参数
         │
         ▼
检查 permissions
         │
         ▼
调用 Tool.execute()
         │
         ▼
记录 TraceEvent (inputs/outputs)
         │
         ▼
返回 ToolOutput 给 LLM
```

**关键代码**：
- 执行入口：`crates/executor/src/runner/loop/tool_execution.rs`
- MCP 集成：`crates/executor/src/runner/mcp/tool_wrapper.rs`

---

## ⚠️ 注意事项

1. **文件路径安全性** — 所有路径必须在工作空间内
2. **Shell 命令限制** — 禁止危险命令和无限循环
3. **call_agent 深度** — 防止递归过深导致栈溢出
4. **权限动态调整** — 可在 Runtime 中临时授权特定工具

---

## 📚 相关文档

| 文档 | 说明 |
|------|------|
| [SKILL-TASK 绑定机制](../backend/SkillTaskBinding.md) | 工具如何与技能关联 |
| [MCP 工具集成](../backend/MCPIntegration.md) | 外部 MCP 服务器的接入方式 |

---

## 🎯 本质总结

> **工具是 Agent 的手脚，权限是 SKILL 的动态授权。**  
> TOOL-first 架构下，Agent 拥有全量能力，但能否调用取决于当前任务的 Skill 配置。
