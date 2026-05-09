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