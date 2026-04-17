# MCP.md - Model Context Protocol 集成机制

## 概述

ArtifactTrace 支持 MCP (Model Context Protocol) 标准，允许外部 MCP Server 提供工具供 Agent 使用。MCP 工具与内置工具统一注册，通过 ToolRegistry 管理。

---

## 架构设计

```text
┌─────────────────────────────────────────────────────────────┐
│                    McpManager (Global)                      │
│  - 启动时预初始化 MCP clients                                 │
│  - 缓存工具列表                                               │
│  - 管理 client 生命周期                                       │
└─────────────────────────────────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────┐
│                     McpClient                               │
│  - initialize() → 与 Server 握手                             │
│  - list_tools() → 获取可用工具                                │
│  - call_tool() → 执行工具                                     │
│  - tools_cache → 缓存工具列表                                 │
└─────────────────────────────────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────┐
│                   McpTransport                              │
│  ┌──────────────────┐  ┌──────────────────┐                │
│  │ HttpTransport    │  │ StdioTransport   │                │
│  │ - HTTP POST      │  │ - Child process  │                │
│  │ - SSE support    │  │ - stdin/stdout   │                │
│  └──────────────────┘  └──────────────────┘                │
└─────────────────────────────────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────┐
│                    Protocol Layer                           │
│  - McpRequest (JSON-RPC 2.0)                                │
│  - McpResponse, McpTool, McpError                           │
└─────────────────────────────────────────────────────────────┘
```

---

## 配置方式

在 `settings.json` 中配置 MCP Servers：

```json
{
  "mcp_servers": {
    "playwright": {
      "transport": "stdio",
      "command": "npx",
      "args": ["-y", "@anthropic-ai/mcp-server-playwright"],
      "env": {}
    },
    "browser": {
      "transport": "http",
      "url": "http://localhost:3001/mcp",
      "headers": {}
    }
  }
}
```

### Transport 类型

| Transport | 配置字段 | 说明 |
|-----------|---------|------|
| `stdio` | `command`, `args`, `env` | 启动子进程，通过 stdin/stdout 通信 |
| `http` | `url`, `headers` | HTTP POST + SSE 通信 |

---

## 初始化流程

### 1. 启动时初始化 McpManager

```rust
// crates/api/src/mcp.rs
pub async fn init_mcp_manager(settings: &Settings) {
    let manager = get_mcp_manager();
    manager.initialize(settings).await?;
}
```

### 2. 创建 MCP Clients

```rust
// crates/executor/src/runner/mcp/manager.rs
impl McpManager {
    pub async fn initialize(&self, settings: &Settings) -> Result<()> {
        for (server_name, config) in &settings.mcp_servers {
            // 创建 client
            let client = create_client_from_config(config)?;
            
            // 执行握手
            client.initialize().await?;
            
            // 获取工具列表
            let tools = client.list_tools().await?;
            
            // 缓存工具
            self.cache_tools(server_name, tools);
            
            // 保存 client
            self.clients.insert(server_name.clone(), client);
        }
        
        Ok(())
    }
}
```

---

## 工具注册

### register_mcp_tools()

```rust
pub async fn register_mcp_tools(registry: &ToolRegistry) -> Result<()> {
    let manager = get_mcp_manager();
    
    for (server_name, cached_tools) in manager.get_cached_tools() {
        for tool_info in cached_tools {
            // 创建 wrapper
            let wrapper = McpToolWrapper::new(server_name.clone(), tool_info.clone());
            
            // 注册到 registry
            registry.register(wrapper)?;
        }
    }
    
    Ok(())
}
```

### McpToolWrapper

```rust
pub struct McpToolWrapper {
    server_name: String,
    tool_info: CachedToolInfo,
}

impl Tool for McpToolWrapper {
    fn name(&self) -> &str {
        &self.tool_info.name
    }
    
    fn description(&self) -> &str {
        &self.tool_info.description
    }
    
    fn parameters_schema(&self) -> serde_json::Value {
        self.tool_info.input_schema.clone()
    }
    
    async fn execute(&self, params: Value, ctx: &RunnerContext) -> Result<ToolOutput, ToolError> {
        // 获取对应的 MCP client
        let manager = get_mcp_manager();
        let client = manager.get_client(&self.server_name)?;
        
        // 调用 MCP tool
        let result = client.call_tool(&self.tool_info.name, params).await?;
        
        // 转换结果
        Ok(ToolOutput::text(result.content, result.duration_ms))
    }
}
```

---

## MCP Protocol

### JSON-RPC 2.0 格式

```json
// Request
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "initialize",
  "params": {
    "protocolVersion": "2024-11-05",
    "capabilities": {},
    "clientInfo": { "name": "ArtifactTrace", "version": "1.0" }
  }
}

// Response
{
  "jsonrpc": "2.0",
  "id": 1,
  "result": {
    "protocolVersion": "2024-11-05",
    "capabilities": { "tools": {} },
    "serverInfo": { "name": "playwright", "version": "1.0" }
  }
}
```

### list_tools 方法

```json
// Request
{ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }

// Response
{
  "jsonrpc": "2.0",
  "id": 2,
  "result": {
    "tools": [
      {
        "name": "browser_navigate",
        "description": "Navigate to a URL",
        "inputSchema": {
          "type": "object",
          "properties": {
            "url": { "type": "string" }
          },
          "required": ["url"]
        }
      }
    ]
  }
}
```

### call_tool 方法

```json
// Request
{
  "jsonrpc": "2.0",
  "id": 3,
  "method": "tools/call",
  "params": {
    "name": "browser_navigate",
    "arguments": { "url": "https://example.com" }
  }
}

// Response
{
  "jsonrpc": "2.0",
  "id": 3,
  "result": {
    "content": [
      { "type": "text", "text": "Navigated to https://example.com" }
    ],
    "isError": false
  }
}
```

---

## Playwright MCP Server

### 配置示例

```json
{
  "mcp_servers": {
    "playwright": {
      "transport": "stdio",
      "command": "npx",
      "args": ["-y", "@anthropic-ai/mcp-server-playwright"],
      "env": {
        "BROWSER_HEADLESS": "true"
      }
    }
  }
}
```

### 提供的工具

| 工具名 | 功能 |
|--------|------|
| `browser_navigate` | 导航到 URL |
| `browser_click` | 点击元素 |
| `browser_type` | 输入文本 |
| `browser_screenshot` | 截图 |
| `browser_eval` | 执行 JavaScript |
| `browser_scroll` | 滚动页面 |

---

## HTTP Transport

### 实现

```rust
pub struct HttpTransport {
    url: String,
    headers: HashMap<String, String>,
}

impl McpTransport for HttpTransport {
    async fn send(&self, request: McpRequest) -> Result<McpResponse> {
        let client = reqwest::Client::new();
        
        let response = client
            .post(&self.url)
            .headers(self.headers.clone())
            .json(&request)
            .send()
            .await?;
        
        let result = response.json::<McpResponse>().await?;
        Ok(result)
    }
}
```

---

## Stdio Transport

### 实现

```rust
pub struct StdioTransport {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl McpTransport for StdioTransport {
    async fn send(&self, request: McpRequest) -> Result<McpResponse> {
        // 写入 stdin
        let json = serde_json::to_string(&request)?;
        self.stdin.write_all(json.as_bytes())?;
        self.stdin.write_all(b"\n")?;
        
        // 读取 stdout
        let mut line = String::new();
        self.stdout.read_line(&mut line)?;
        
        let response = serde_json::from_str(&line)?;
        Ok(response)
    }
}
```

---

## 工具权限控制

Agent 的 `tool_permissions` 配置控制 MCP 工具使用：

```yaml
# agent.yaml
tool_permissions:
  mode: "whitelist"  # 或 "blacklist" 或 "all"
  allowed:
    - "read_file"
    - "write_file"
    - "browser_navigate"  # MCP 工具
  denied:
    - "delete_file"
```

---

## 错误处理

### MCP Server 不可达

```rust
// Client 连接失败
let client = create_client_from_config(config);
if let Err(e) = client {
    tracing::error!("Failed to create MCP client for {}: {}", server_name, e);
    // 继续处理其他 servers
    continue;
}
```

### 工具调用失败

```rust
// 工具执行错误
let result = client.call_tool(&name, params).await;
if let Err(e) = result {
    // 返回 ToolError
    return Err(ToolError::ExecutionFailed(format!("MCP tool failed: {}", e)));
}
```

---

## Shutdown

```rust
pub async fn shutdown_mcp_clients() {
    let manager = get_mcp_manager();
    manager.shutdown().await;
}

impl McpManager {
    pub async fn shutdown(&self) {
        for (_, client) in &self.clients {
            // 发送 shutdown 通知
            client.shutdown().await;
        }
        
        self.clients.clear();
    }
}
```