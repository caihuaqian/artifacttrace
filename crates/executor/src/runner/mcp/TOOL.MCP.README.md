# MCP (Model Context Protocol) Integration

本文档描述 ArtifactTrace 的 MCP 集成实现，包括配置、数据结构、调用流程等。

## 目录

1. [概述](#概述)
2. [如何配置](#如何配置)
3. [获取 MCP Server 信息](#获取-mcp-server-信息)
4. [内存数据结构](#内存数据结构)
5. [工具提示词构建](#工具提示词构建)
6. [完整调用流程](#完整调用流程)
7. [文件结构](#文件结构)
8. [扩展与定制](#扩展与定制)

---

## 概述

MCP (Model Context Protocol) 是一种标准协议，允许 AI Agent 调用外部工具服务器提供的功能。ArtifactTrace 的 MCP 集成支持：

- **HTTP 传输**: 连接远程 MCP Server (如 Notion, GitHub)
- **Stdio 传输**: 启动本地子进程作为 MCP Server (如 filesystem, sqlite)
- **工具自动注册**: MCP 工具自动转换为 ArtifactTrace 工具
- **工具权限过滤**: 基于 Agent 配置过滤可用工具
- **缓存机制**: 预初始化 MCP 连接，缓存工具列表

---

## 如何配置

### 1. settings.json 配置

在 `workspace/.at/settings.json` 中添加 `mcpServers` 配置：

```json
{
  "token": "your_token",
  "workspacePath": "/path/to/workspace",
  "api": { "host": "127.0.0.1", "port": 8080 },
  "modelProviders": { ... },
  "mcpServers": [
    {
      "name": "filesystem",
      "transport": {
        "type": "stdio",
        "command": "npx",
        "args": ["-y", "@modelcontextprotocol/server-filesystem", "/path/to/allowed/dir"],
        "env": {}
      },
      "enabled": true
    },
    {
      "name": "notion",
      "transport": {
        "type": "http",
        "url": "https://mcp.notion.com/mcp"
      },
      "enabled": true
    }
  ]
}
```

### 2. 配置字段说明

| 字段 | 类型 | 必填 | 说明 |
|------|------|------|------|
| `name` | String | ✓ | Server 唯一标识，用于工具名前缀 |
| `enabled` | bool | | 是否启用，默认 `true` |
| `transport.type` | String | ✓ | 传输类型: `http` 或 `stdio` |
| `transport.url` | String | HTTP必填 | Server URL |
| `transport.command` | String | Stdio必填 | 启动命令 |
| `transport.args` | [String] | | 命令参数 |
| `transport.env` | Map | | 环境变量 |

### 3. Agent 工具权限配置

在 `agents/{agent_id}/agent.json` 中配置工具权限：

```json
{
  "id": "阿工",
  "name": "阿工",
  "constraints": {
    "tool_permissions": {
      "mode": "whitelist",
      "allowed": ["read_file", "write_file", "filesystem_read_file"],
      "denied": ["shell"]
    }
  }
}
```

权限模式：
- `all`: 允许所有工具（默认）
- `whitelist`: 仅允许 `allowed` 中的工具
- `blacklist`: 禁止 `denied` 中的工具

---

## 获取 MCP Server 信息

### 初始化时自动获取

应用启动时，`McpManager` 会自动：

1. 读取 `settings.json` 中的 `mcpServers` 配置
2. 为每个启用的 server 创建 `McpClient`
3. 调用 `initialize()` 握手
4. 调用 `list_tools()` 获取工具列表
5. 缓存工具信息到内存

```rust
// 启动时初始化
let manager = get_mcp_manager();
manager.initialize(&settings).await?;
```

### 手动获取 Server 信息

```rust
// 获取所有已连接的 server 名称
let servers = manager.get_server_names().await;
// ["filesystem", "notion"]

// 获取某个 server 的工具缓存
let tools = manager.get_cached_tools("filesystem").await;
// [CachedToolInfo { tool_name: "read_file", prefixed_name: "filesystem_read_file", ... }, ...]

// 获取所有缓存的工具
let all_tools = manager.get_all_cached_tools().await;
// {"filesystem": [...], "notion": [...]}
```

### 重新初始化某个 Server

```rust
// 重新连接并获取最新工具列表
manager.reinitialize_server("filesystem", &settings).await?;
```

---

## 内存数据结构

### 1. 全局 MCP Manager

```rust
// 单例模式，全局唯一
pub struct McpManager {
    /// 已初始化的 MCP 客户端 (server_name -> McpClient)
    clients: RwLock<HashMap<String, Arc<McpClient>>>,

    /// 缓存的工具信息 (server_name -> Vec<CachedToolInfo>)
    tool_cache: RwLock<HashMap<String, Vec<CachedToolInfo>>>,

    /// 是否已初始化
    initialized: RwLock<bool>,
}

/// 缓存的工具信息
pub struct CachedToolInfo {
    pub tool_name: String,       // 原始工具名: "read_file"
    pub prefixed_name: String,   // 前缀名称: "filesystem_read_file"
    pub description: String,     // 工具描述
}
```

### 2. MCP Client

```rust
pub struct McpClient {
    /// 传输层 (HTTP/Stdio)
    transport: Arc<dyn McpTransport>,

    /// Server 名称
    server_name: String,

    /// 请求 ID 计数器
    next_id: AtomicU64,

    /// 工具列表缓存
    tools_cache: RwLock<Option<Vec<McpTool>>>,

    /// 是否已初始化
    initialized: RwLock<bool>,
}
```

### 3. MCP Tool

```rust
pub struct McpTool {
    pub name: String,              // 工具名
    pub description: String,       // 描述
    pub input_schema: Value,       // JSON Schema 参数定义
    pub annotations: Option<McpToolAnnotations>,
}

pub struct McpToolAnnotations {
    pub destructive_hint: bool,    // 是否破坏性操作
    pub read_only_hint: bool,      // 是否只读
    // ...
}
```

### 4. Tool Wrapper

```rust
pub struct McpToolWrapper {
    pub tool: McpTool,             // MCP 工具定义
    pub prefixed_name: String,     // 前缀名称
    pub client: Arc<McpClient>,    // 所属客户端
}

impl Tool for McpToolWrapper {
    fn name(&self) -> &str { &self.prefixed_name }
    fn description(&self) -> &str { &self.tool.description }
    fn parameters_schema(&self) -> Value { self.tool.input_schema.clone() }
    async fn execute(&self, params: Value, ctx: &RunnerContext) -> Result<ToolOutput, ToolError>;
}
```

### 5. 数据流图

```
settings.json
     │
     ▼
┌─────────────────────────────────────────────────────────────┐
│                      McpManager (Global)                    │
│  ┌─────────────────────────────────────────────────────┐   │
│  │ clients: HashMap<String, Arc<McpClient>>            │   │
│  │   "filesystem" -> McpClient { transport: Stdio }    │   │
│  │   "notion"     -> McpClient { transport: HTTP }     │   │
│  └─────────────────────────────────────────────────────┘   │
│  ┌─────────────────────────────────────────────────────┐   │
│  │ tool_cache: HashMap<String, Vec<CachedToolInfo>>    │   │
│  │   "filesystem" -> [read_file, write_file, ...]      │   │
│  │   "notion"     -> [search, create_page, ...]        │   │
│  └─────────────────────────────────────────────────────┘   │
└─────────────────────────────────────────────────────────────┘
```

---

## 工具提示词构建

### 1. 工具注册流程

```rust
// 在 RunExecutor 中注册工具
pub async fn register_tools(&self, registry: &Arc<ToolRegistry>) {
    // 注册内置工具
    register_builtin_tools(registry);

    // 注册 MCP 工具
    let manager = get_mcp_manager();
    manager.register_tools(registry).await?;
}
```

### 2. 提示词构建流程

当 Agent 调用 LLM 时，工具定义通过以下流程构建：

```rust
// loop.rs:266 - 获取过滤后的工具定义
let tool_defs = self.tools.filtered_definitions(&ctx.tool_permissions).await;
```

`filtered_definitions` 内部逻辑：

```rust
// registry.rs
pub async fn filtered_definitions(&self, permissions: &ToolPermissions) -> Vec<ToolDefinition> {
    let tools = self.tools.read().await;
    tools
        .values()
        .filter(|t| permissions.is_tool_allowed(t.name()))  // 权限过滤
        .map(|t| t.definition())
        .collect()
}
```

### 3. 权限检查逻辑

```rust
// agent.rs
impl ToolPermissions {
    pub fn is_tool_allowed(&self, tool_name: &str) -> bool {
        match self.mode {
            ToolPermissionMode::All => {
                // 允许所有，但检查 denied 列表
                !self.denied.contains(&tool_name.to_string())
            }
            ToolPermissionMode::Whitelist => {
                // 必须在 allowed 中，且不在 denied 中
                self.allowed.contains(&tool_name.to_string())
                    && !self.denied.contains(&tool_name.to_string())
            }
            ToolPermissionMode::Blacklist => {
                // 不在 denied 中即可
                !self.denied.contains(&tool_name.to_string())
            }
        }
    }
}
```

### 4. 最终发送给 LLM 的工具定义

```json
[
  {
    "name": "read_file",
    "description": "Read file contents",
    "parameters": {
      "type": "object",
      "properties": {
        "path": { "type": "string" }
      },
      "required": ["path"]
    }
  },
  {
    "name": "filesystem_read_file",
    "description": "Read a file from the allowed directory",
    "parameters": {
      "type": "object",
      "properties": {
        "path": { "type": "string" }
      },
      "required": ["path"]
    }
  }
]
```

---

## 完整调用流程

### 启动阶段

```
1. 应用启动
   │
   ▼
2. 加载 settings.json
   │
   ▼
3. McpManager.initialize(&settings)
   │
   ├─→ 读取 settings.mcpServers
   │
   ├─→ 对每个 enabled server:
   │     ├─→ 创建 McpClient (HTTP/Stdio)
   │     ├─→ client.initialize() - JSON-RPC 握手
   │     ├─→ client.list_tools() - 获取工具列表
   │     ├─→ 缓存到 tool_cache
   │     └─→ 存储到 clients
   │
   ▼
4. MCP 服务就绪
```

### Run 执行阶段

```
1. Agent 发起 Run
   │
   ▼
2. 创建 ToolRegistry
   │
   ├─→ register_builtin_tools() - 注册内置工具
   │
   ├─→ McpManager.register_tools() - 注册 MCP 工具
   │     └─→ 对每个缓存的 client:
   │           └─→ 创建 McpToolWrapper 并注册
   │
   ▼
3. 构建 RunnerContext
   │
   └─→ ctx.tool_permissions = agent.constraints.tool_permissions
   │
   ▼
4. AgenticLoop.run()
   │
   ├─→ 每轮迭代:
   │     ├─→ filtered_definitions(&tool_permissions) - 过滤工具
   │     ├─→ 构建 LLM 请求（包含工具定义）
   │     ├─→ LLM 返回 tool_calls
   │     ├─→ 检查权限: is_tool_allowed(&call.name)
   │     ├─→ 执行工具
   │     └─→ 继续迭代或返回
   │
   ▼
5. Run 完成
```

### 工具调用流程

```
1. LLM 返回 tool_call: { name: "filesystem_read_file", arguments: {...} }
   │
   ▼
2. 从 ToolRegistry 获取工具
   │
   ▼
3. 权限检查
   │
   ├─→ 不允许: 返回错误
   │
   └─→ 允许: 继续
   │
   ▼
4. 执行 McpToolWrapper.execute()
   │
   ├─→ 解析工具名: "filesystem_read_file" -> "read_file"
   │
   ├─→ 调用 McpClient.call_tool("read_file", arguments)
   │     ├─→ 构建 JSON-RPC 请求
   │     ├─→ 通过 Transport 发送
   │     └─→ 接收响应
   │
   └─→ 返回 ToolOutput
   │
   ▼
5. 结果返回给 Agent
```

### 关闭阶段

```
1. 应用关闭
   │
   ▼
2. McpManager.shutdown()
   │
   ├─→ 对每个 client:
   │     └─→ client.shutdown()
   │           └─→ transport.shutdown()
   │                 ├─→ HTTP: 无操作
   │                 └─→ Stdio: kill 子进程
   │
   ▼
3. 清理完成
```

---

## 文件结构

```
crates/
├── core/src/
│   └── config.rs              # McpServerConfig, McpTransportConfig
│
└── executor/src/runner/mcp/
    ├── mod.rs                 # 模块导出
    ├── protocol.rs            # JSON-RPC 协议 (McpRequest, McpResponse, McpTool)
    ├── transport.rs           # McpTransport trait
    ├── http_transport.rs      # HTTP 传输实现
    ├── stdio_transport.rs     # Stdio 传输实现
    ├── client.rs              # McpClient
    ├── tool_wrapper.rs        # McpToolWrapper (Tool trait 实现)
    ├── factory.rs             # 客户端创建工厂
    └── manager.rs             # 全局 MCP 管理器
```

---

## 扩展与定制

### 添加新的传输类型

1. 实现 `McpTransport` trait:

```rust
#[async_trait]
impl McpTransport for MyTransport {
    async fn send(&self, request: &McpRequest, headers: &HashMap<String, String>)
        -> Result<McpResponse, ToolError>;

    async fn shutdown(&self) -> Result<(), ToolError>;
}
```

2. 在 `McpTransportConfig` 中添加配置枚举:

```rust
pub enum McpTransportConfig {
    Http { url: String },
    Stdio { command: String, args: Vec<String>, env: HashMap<String, String> },
    MyTransport { /* ... */ },
}
```

3. 在 `factory.rs` 中添加创建逻辑

### 自定义工具权限

在 `agent.json` 中为特定 MCP 工具配置权限:

```json
{
  "constraints": {
    "tool_permissions": {
      "mode": "all",
      "tools": {
        "filesystem_delete_file": {
          "enabled": false,
          "requires_approval": true
        }
      }
    }
  }
}
```

### 工具执行超时

MCP 工具默认超时为 5 分钟，可以在 `McpToolWrapper` 中修改:

```rust
fn execution_timeout(&self) -> Duration {
    Duration::from_secs(300)  // 5 分钟
}
```

---

## 注意事项

1. **Stdio 进程管理**: Stdio MCP Server 作为子进程运行，需要正确处理进程生命周期
2. **工具名冲突**: MCP 工具使用 `{server_name}_{tool_name}` 格式避免冲突
3. **权限一致性**: 工具定义和执行都会检查权限，双重保护
4. **缓存刷新**: 如果 MCP Server 工具列表变化，需要调用 `reinitialize_server()`
5. **错误处理**: 连接失败、超时、工具执行错误都有详细日志

---

## 测试

```bash
# 运行 MCP 相关测试
cargo test -p artifacttrace-executor mcp::

# 运行特定测试
cargo test -p artifacttrace-executor test_mcp_tool_deserialize
```

---

## 参考

- [MCP 官方规范](https://modelcontextprotocol.io/)
- [IronClaw MCP 实现](/Users/huaqiancai/GitRepo/ironclaw/src/tools/mcp/)
- `TODO.MCP.md` - 开发计划文档