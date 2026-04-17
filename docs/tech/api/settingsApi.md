# settingsApi.md - Settings API

## 概述

Settings API 提供全局设置和 Agent 配置的获取、更新功能。通过 WebSocket 调用。

---

## API 列表

| API | 说明 |
|-----|------|
| `settings.get` | 获取全局设置 |
| `settings.update` | 更新全局设置 |

---

## settings.get

获取全局 Workspace 设置。

### 请求

```json
{
  "type": "settings.get",
  "payload": {}
}
```

### 响应

```json
{
  "type": "settings.get",
  "payload": {
    "api_keys": {
      "openai": "sk-xxx",
      "anthropic": "sk-xxx"
    },
    "default_model": "openai-gpt-4",
    "max_agent_depth": 5,
    "mcp_servers": {
      "playwright": {
        "transport": "stdio",
        "command": "npx",
        "args": ["-y", "@anthropic-ai/mcp-server-playwright"],
        "env": {
          "BROWSER_HEADLESS": "true"
        }
      }
    },
    "file_watcher": {
      "enabled": true
    },
    "compact_threshold": 10000
  }
}
```

---

## settings.update

更新全局设置。

### 请求

```json
{
  "type": "settings.update",
  "payload": {
    "api_keys": {
      "openai": "sk-new-key"
    },
    "default_model": "anthropic-claude-3"
  }
}
```

### 参数说明

支持部分更新，只传入需要更新的字段。

| 参数 | 说明 |
|------|------|
| `api_keys` | API 密钥配置 |
| `default_model` | 默认模型 |
| `max_agent_depth` | Agent 递归深度限制 |
| `mcp_servers` | MCP Server 配置 |
| `file_watcher` | 文件监听配置 |
| `compact_threshold` | 压缩阈值 |

### 响应

```json
{
  "type": "settings.update",
  "payload": {
    "updated": true
  }
}
```

---

## 设置结构

### Settings

```typescript
interface Settings {
  api_keys: Record<string, string>;
  default_model: string;
  max_agent_depth: number;
  mcp_servers: Record<string, McpServerConfig>;
  file_watcher: {
    enabled: boolean;
    exclude_patterns?: string[];
  };
  compact_threshold: number;
}
```

### McpServerConfig

```typescript
interface McpServerConfig {
  transport: 'stdio' | 'http';
  command?: string;
  args?: string[];
  url?: string;
  env?: Record<string, string>;
}
```

---

## 持久化位置

设置存储在 `workspace/.at/settings.json`：

```json
{
  "api_keys": { ... },
  "default_model": "...",
  "mcp_servers": { ... }
}
```

---

## 注意事项

1. **敏感信息**：API Key 等敏感信息不写入 trace.jsonl
2. **部分更新**：支持部分字段更新，不影响其他设置
3. **持久化**：设置自动持久化到 settings.json
4. **环境变量**：MCP Server 支持环境变量配置