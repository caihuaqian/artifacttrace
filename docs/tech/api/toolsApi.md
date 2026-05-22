# toolsApi.md - Tools API

## 概述

Tools API 提供可用工具列表，包括内置工具和 MCP 工具。

---

## API 列表

| API | 说明 |
|-----|------|
| `tools.list` | 获取所有工具列表 |
| `tools.get` | 获取单个工具详情 |

---

## tools.list

获取所有可用工具列表。

### 请求

```json
{
  "type": "tools.list",
  "payload": {}
}
```

### 响应

```json
{
  "type": "tools.list",
  "payload": {
    "tools": [
      {
        "name": "read_file",
        "type": "builtin",
        "description": "读取文件内容",
        "parameters": {
          "path": { "type": "string", "required": true }
        }
      },
      {
        "name": "write_file",
        "type": "builtin",
        "description": "写入文件内容",
        "parameters": {
          "path": { "type": "string", "required": true },
          "content": { "type": "string", "required": true }
        }
      },
      {
        "name": "browser_navigate",
        "type": "mcp",
        "source": "playwright",
        "description": "导航到指定 URL",
        "parameters": {
          "url": { "type": "string", "required": true }
        }
      }
    ]
  }
}
```

---

## tools.get

获取单个工具详情。

### 请求

```json
{
  "type": "tools.get",
  "payload": {
    "tool_name": "read_file"
  }
}
```

### 响应

```json
{
  "type": "tools.get",
  "payload": {
    "tool": {
      "name": "read_file",
      "type": "builtin",
      "description": "读取文件内容",
      "parameters": {
        "path": { "type": "string", "required": true, "description": "文件路径" },
        "offset": { "type": "integer", "required": false, "description": "起始行号" },
        "limit": { "type": "integer", "required": false, "description": "读取行数" }
      },
      "returns": {
        "type": "string",
        "description": "文件内容"
      }
    }
  }
}
```

---

## 工具类型

| type | 说明 |
|------|------|
| `builtin` | 内置工具 |
| `mcp` | MCP Server 提供的工具 |

---

## 内置工具列表

| 工具 | 说明 |
|------|------|
| `read_file` | 读取文件 |
| `write_file` | 写入文件 |
| `delete_file` | 删除文件 |
| `search_file` | 搜索文件内容 |
| `glob` | 文件名匹配 |
| `run_shell` | 执行 Shell 命令 |
| `call_agent` | 委托给其他 Agent |
| `external_agent` | 操作外部智能体 |

---

## call_agent 工具

内置智能体委托任务给其他智能体（内置或外部）执行。

### 参数

```json
{
  "agent_id": "数据分析助手",
  "prompt": "请分析这个 CSV 文件...",
  "injection_plan": {
    "working_items": [...]
  }
}
```

### 执行流程

1. 检查目标智能体类型
2. 如果是内置智能体：
   - 创建子 Run
   - 继承父 Run 的上下文
   - 执行 Agentic Loop
   - 返回结果到父智能体
3. 如果是外部智能体：
   - 推送 `call_agent.request` 事件到前端
   - 前端确认后入队 ExternalAgentQueue
   - Worker 执行 runner.sh send
   - 创建 return_run 返回结果

### Return Run 机制

子智能体完成后，自动创建一个 return_run：
- 父智能体通过 model_call 获取子智能体结果
- return_run 包含子智能体的输出摘要
- 支持嵌套调用（depth 递增）

---

## external_agent 工具

内置智能体操作外部智能体（init/send/status/takeover/update_context/delete）。

### 参数

```json
{
  "agent_id": "akou",
  "command": "send",
  "prompt": "请完成代码重构...",
  "context_update": "...",
  "injection_plan": {...}
}
```

### 命令类型

| command | 说明 |
|---------|------|
| `init` | 初始化外部智能体会话 |
| `send` | 发送消息执行任务 |
| `status` | 查询会话状态 |
| `takeover` | 接管会话 |
| `update_context` | 更新上下文 |
| `delete` | 删除实例 |

### 执行流程

1. 构造 QueuedRequest（包含 command、params）
2. 入队 ExternalAgentQueue（基于 SESSION_ID）
3. 返回 `{status: "queued"}`
4. Worker 监听 Notify 执行
5. PTY 执行 `runner.sh <command>`
6. 推送完成事件
7. 创建 return_run（如果有 parent_run_id）

### 与 call_agent 的区别

| 特性 | call_agent | external_agent |
|------|------------|----------------|
| 目标 | 内置或外部智能体 | 仅外部智能体 |
| 交互 | 自动执行 | 可选前端确认 |
| 命令 | 只有 send | 五种命令 |
| 返回 | 自动 return_run | 仅 send 有 return_run |

---

## MCP 工具列表

来自 Playwright MCP Server：

| 工具 | 说明 |
|------|------|
| `browser_navigate` | 导航到 URL |
| `browser_click` | 点击元素 |
| `browser_type` | 输入文本 |
| `browser_screenshot` | 截图 |
| `browser_eval` | 执行 JavaScript |
| `browser_scroll` | 滚动页面 |

---

## 工具权限

Agent 通过 ToolPermissions 控制工具访问：

```yaml
tool_permissions:
  mode: "whitelist"
  allowed: ["read_file", "write_file"]
  denied: []
```

---

## 注意事项

1. **动态工具**：MCP 工具动态加载，取决于 MCP Server 状态
2. **权限检查**：调用前检查 Agent 权限
3. **参数验证**：调用前验证参数格式
4. **工具发现**：启动时扫描 MCP 工具