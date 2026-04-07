# MCP (Model Context Protocol) Integration TODO

本文档记录 ArtifactTrace 成 MCP (Model Context Protocol) 的开发计划。

## 目标

通过在 `settings.json` 中配置 MCP Server，使得 Agent 可以调用 MCP Server 提供的工具作为扩展能力。

## 参考源码

IronClaw 的 MCP 实现在 `/Users/huaqiancai/GitRepo/ironclaw/src/tools/mcp/`：

```
ironclaw/src/tools/mcp/
├── mod.rs              # 模块入口
├── config.rs           # MCP Server 配置结构 (McpServerConfig, McpServersFile)
├── client.rs           # MCP 客户端 (McpClient)
├── factory.rs          # 客户端工厂 (create_client_from_config)
├── protocol.rs         # JSON-RPC 协议定义 (McpRequest, McpResponse, McpTool)
├── transport.rs        # 传输层 Trait (McpTransport)
├── http_transport.rs   # HTTP 传输实现
├── stdio_transport.rs  # Stdio 传输实现 (子进程通信)
├── unix_transport.rs   # Unix Socket 传输实现
├── process.rs          # 子进程管理 (McpProcessManager)
├── session.rs          # 会话管理 (McpSessionManager)
└── auth.rs             # OAuth 认证
```

---

## ✅ Phase 1: 配置层 (Settings + Config) - COMPLETED

### 1.1 扩展 Settings 结构

**文件**: `crates/core/src/config.rs` ✅

**参考**: `ironclaw/src/tools/mcp/config.rs:16-61` (McpTransportConfig, McpServerConfig)

**已完成**:
1. ✅ 在 `Settings` 结构中添加 `mcp_servers` 字段
2. ✅ 定义 `McpServerConfig` 结构体
3. ✅ 定义 `McpTransportConfig` 枚举 (Http, Stdio)
4. ✅ 添加 `get_enabled_mcp_servers()` 和 `get_mcp_server()` 方法
5. ✅ 添加测试用例

---

## ✅ Phase 2: 协议层 (Protocol) - COMPLETED

### 2.1 创建 MCP 协议定义

**文件**: `crates/executor/src/runner/mcp/protocol.rs` ✅

**参考**: `ironclaw/src/tools/mcp/protocol.rs:1-200`

**已完成**:
1. ✅ `McpRequest` 结构体 (JSON-RPC 请求)
2. ✅ `McpResponse` 结构体 (JSON-RPC 响应)
3. ✅ `McpTool` 结构体 (工具定义)
4. ✅ `McpError` 结构体 (错误)
5. ✅ 请求构建方法：
   - `McpRequest::initialize()` - 初始化握手
   - `McpRequest::initialized_notification()` - 初始化完成通知
   - `McpRequest::list_tools()` - 列出工具
   - `McpRequest::call_tool()` - 调用工具
6. ✅ 结果类型：
   - `InitializeResult` - 初始化结果
   - `ListToolsResult` - 工具列表结果
   - `CallToolResult` - 工具调用结果
   - `ContentBlock` - 内容块 (Text, Image, Resource)
7. ✅ 工具注解支持 (`McpToolAnnotations`)
8. ✅ 添加测试用例 (11 tests)

---

## ✅ Phase 3: 传输层 (Transport) - COMPLETED

### 3.1 定义传输 Trait

**文件**: `crates/executor/src/runner/mcp/transport.rs` ✅

**已完成**:
1. ✅ `McpTransport` trait 定义
2. ✅ `write_jsonrpc_line` - 序列化并写入 JSON-RPC 请求
3. ✅ `spawn_jsonrpc_reader` - 后台任务读取响应
4. ✅ `stream_transport_send` - 流式传输发送逻辑

### 3.2 实现 HTTP 传输

**文件**: `crates/executor/src/runner/mcp/http_transport.rs` ✅

**已完成**:
1. ✅ 使用 `reqwest` 发送 HTTP POST 请求
2. ✅ 支持 JSON 和 SSE 响应
3. ✅ 202 Accepted 处理 (notifications)
4. ✅ 错误处理和 body 清理
5. ✅ 测试用例

### 3.3 实现 Stdio 传输

**文件**: `crates/executor/src/runner/mcp/stdio_transport.rs` ✅

**已完成**:
1. ✅ 启动子进程
2. ✅ 通过 stdin 发送 JSON-RPC 请求
3. ✅ 从 stdout 读取 JSON-RPC 响应
4. ✅ 使用后台任务异步读取响应
5. ✅ stderr 日志输出
6. ✅ shutdown 清理资源
7. ✅ 测试用例

---

## ✅ Phase 4: 客户端层 (Client) - COMPLETED

### 4.1 创建 MCP 客户端

**文件**: `crates/executor/src/runner/mcp/client.rs` ✅

**已完成**:
1. ✅ `McpClient` 结构体
2. ✅ `new_http()` - 创建 HTTP 客户端
3. ✅ `new_with_transport()` - 创建自定义传输客户端
4. ✅ `initialize()` - 初始化握手 (含缓存)
5. ✅ `list_tools()` - 列出工具 (含缓存)
6. ✅ `call_tool()` - 调用工具
7. ✅ `clear_cache()` - 清除缓存
8. ✅ `shutdown()` - 关闭连接
9. ✅ `test_connection()` - 测试连接
10. ✅ `strip_top_level_nulls()` - 参数清理

### 4.2 实现 Tool 包装器

**文件**: `crates/executor/src/runner/mcp/tool_wrapper.rs` ✅

**已完成**:
1. ✅ `McpToolWrapper` 结构体
2. ✅ 实现 `Tool` trait
3. ✅ 工具名称前缀：`{server_name}_{tool_name}`
4. ✅ 调用 MCP client 执行工具
5. ✅ 错误处理 (`is_error` 检查)
6. ✅ 5 分钟超时设置

---

## Phase 5: 集成层 (Integration)

### 5.1 工具注册

**文件**: `crates/executor/src/runner/tool.rs` 或新建 `mcp_registry.rs`

**参考**: `ironclaw/src/extensions/manager.rs:1089, 1397` (mcp_clients 注册)

**任务**:
1. 在 `RunExecutor` 或 `ToolRegistry` 中添加 MCP 客户端管理
2. 启动时根据 settings.json 初始化 MCP 客户端
3. 调用 `list_tools()` 获取工具列表并注册

```rust
pub async fn register_mcp_tools(
    registry: &mut ToolRegistry,
    settings: &Settings,
) -> Result<(), String> {
    for server_config in &settings.mcp_servers {
        if !server_config.enabled { continue; }

        let client = create_client_from_config(server_config)?;
        client.initialize().await?;
        let tools = client.create_tools().await?;

        for tool in tools {
            registry.register(tool);
        }
    }
    Ok(())
}
```

### 5.2 生命周期管理

**任务**:
1. 进程启动时初始化 MCP 连接
2. 处理连接失败、重连
3. 进程退出时清理资源（关闭子进程）

---

## Phase 6: CLI 支持

### 6.1 添加 MCP 管理命令

**新文件**: `crates/cli/src/commands/mcp.rs`

**参考**: IronClaw CLI 的 MCP 命令

**命令示例**:
```bash
# 列出已配置的 MCP servers
at mcp list

# 测试连接
at mcp test <server-name>

# 列出 server 提供的工具
at mcp tools <server-name>
```

---

## 文件结构规划

```
crates/
├── core/src/
│   └── config.rs              # 添加 McpServerConfig, McpTransportConfig
│
└── executor/src/runner/
    ├── tool.rs                # Tool trait (已有)
    └── mcp/
        ├── mod.rs             # 模块入口
        ├── protocol.rs        # JSON-RPC 协议定义
        ├── transport.rs       # McpTransport trait
        ├── http_transport.rs  # HTTP 传输
        ├── stdio_transport.rs # Stdio 传输
        ├── client.rs          # McpClient
        └── tool_wrapper.rs    # Tool 包装器
```

---

## MVP 范围

**Phase 1-4** 是 MVP 必需的，先实现：
1. 配置支持 (HTTP 和 Stdio 两种传输)
2. 基本协议 (initialize, list_tools, call_tool)
3. 工具注册

**不包含**:
- OAuth 认证 (P1)
- Unix Socket 传输 (P1)
- 会话管理 (P1)
- 动态客户端注册 (DCR) (P2)

---

## 依赖

```toml
# crates/executor/Cargo.toml
[dependencies]
reqwest = { version = "0.12", features = ["json"] }
tokio = { version = "1", features = ["process", "io-util"] }
```

---

## 验证步骤

1. 配置 `settings.json` 添加 MCP server
2. 启动服务器
3. Agent 对话中调用 MCP 提供的工具
4. 验证工具调用结果正确返回

---

## 参考

- MCP 官方规范: https://modelcontextprotocol.io/
- IronClaw MCP 实现: `/Users/huaqiancai/GitRepo/ironclaw/src/tools/mcp/`