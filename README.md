# ArtifactTrace

> 一个面向文件中心任务、基于原生 trace 的多智能体 LLM 框架。
> A file-centric, trace-native multi-agent LLM framework.

ArtifactTrace 不是一个把任务历史简单拼成聊天记录的 agent 框架。
它面向的是**文件、目录和中间工件驱动**的复杂任务：例如文档整理、代码修改、目录重构、产物生成，以及多个 agent 跨多轮 run 的接力协作。

在这类任务中，真正重要的往往不是"谁说了什么"，而是：

- 哪些文件被读取了
- 哪些文件被修改了
- 最近产生了哪些分析结果和共享工件
- 当前工作区现在是什么状态
- 哪些历史观察在文件更新后已经失效

为此，ArtifactTrace 采用两条核心设计原则：

- **File-Centric**：上下文围绕文件、目录和共享工件组织，而不是围绕聊天消息组织；
- **Trace-Native**：上下文直接建立在 run 的原生执行 trace 上，包括文件读写、工具调用和中间结果。

基于这两点，ArtifactTrace 提出了一种 **Five-Layer Context Architecture**，将当前 agent 的输入分为：

1. **身份规则**：当前 agent 是谁、职责是什么、如何协作
2. **历史摘要**：更早期 run 沉淀下来的长期事实
3. **近期历史**：最近可复用的文件观察、修改结果和分析工件
4. **当前环境**：当前工作区、目录结构、关键文件和运行时状态
5. **用户问题**：当前轮的直接任务请求

此外，ArtifactTrace 采用的是一种 **Stable Agents + Dynamic Skills** 的组织方式：

- agent 是按工具能力划分、长期稳定存在的"施工队"；
- skill 则围绕具体 task 动态检索、生成和注入。

这使系统既保留了稳定的协作边界，又能适应不同任务的特殊需求。

## Why this project?

许多现有 agent 框架更适合"场景驱动的会话任务"，而 ArtifactTrace 关注的是**文件中心、可追踪、可复用、可续接**的工作流。
它特别适合：

- 文档阅读、改写与整理
- 代码 / 配置文件修改
- 目录结构清理和产物生成
- 多 agent 接力的文件协作流程
- 需要跨 run / 跨 agent 复用文件分析结果的任务

## 快速启动

### 环境要求

- Rust 1.70+ (安装: https://rustup.rs)
- Node.js 18+ & pnpm (安装: `npm install -g pnpm`)
- macOS / Linux / Windows

### 项目结构

```
artifacttrace/
├── .at/                    # 配置目录
│   └── settings.json       # 主配置文件
├── agents/                 # Agent 目录（工作区根目录下）
│   ├── 阿工/               # 文件操作 agent
│   ├── 阿排/               # 协调者 agent
│   ├── 阿器/               # 浏览器操作 agent
│   └── 阿嘴/               # 文本沟通 agent
├── tasks/                  # Task 目录（工作区根目录下）
├── workspace/              # 用户工作区（可选）
├── templates/              # 模板文件
│   ├── settings.json.template
│   ├── .env.example
│   └── at-template/        # 初始化模板
│       ├── AGENTS.md
│       └── TOOLS.md
├── frontend/               # React 前端
└── target/release/at       # 编译后的二进制文件
```

### 第一步：编译项目

```bash
# 编译后端（Release 模式）
cargo build --release

# 编译前端
cd frontend
pnpm install
pnpm build
cd ..
```

### 第二步：创建配置文件

配置文件位于 `.at/settings.json`，相对于 `.at` 目录解析。

```bash
# 创建配置目录
mkdir -p .at

# 从模板复制配置文件
cp templates/settings.json.template .at/settings.json

# 编辑配置文件，填入你的 LLM API 信息
# 必须修改：modelProviders.labgateway.baseUrl 和 apiKey
```

**配置文件说明：**

```json
{
  "token": "at_dev_token_2025",           // API 访问令牌
  "workspacePath": "../",                  // 工作区路径（相对于 .at 目录）
  "defaultModel": "labgateway/bailian-Kimi-k2.5",
  "api": {
    "host": "127.0.0.1",                   // 服务监听地址
    "port": 9090                           // 服务监听端口
  },
  "modelProviders": {
    "labgateway": {
      "baseUrl": "https://your-llm-api/v1",  // LLM API 地址
      "apiKey": "your-api-key",               // API Key
      "api": "openai-completions",
      "models": [...]
    }
  },
  "mcpServers": [...],                     // MCP 服务器配置（可选）
  "trace": {
    "textTrunc": 200000,                   // 文本截断长度
    "toolTrunc": 100000                    // 工具结果截断长度
  }
}
```

**关于 workspacePath：**

- `"../"` 表示工作区在 `.at` 的上一级目录（即项目根目录）
- 这样 `agents/`、`tasks/` 等目录就在项目根目录下
- 也可以使用绝对路径，如 `"/path/to/workspace"`

### 第三步：准备 Agents 目录

Agent 目录结构：

```
agents/
├── 阿工/
│   ├── agent.json       # Agent 元数据
│   ├── AGENTS.md        # Agent 行为手册
│   ├── TOOLS.md         # 工具使用指南
│   ├── memory/          # 记忆目录
│   └── run/             # 运行记录
└── ...
```

可以从模板复制：

```bash
# 如果需要，从模板复制 agents 目录
cp -r templates/at-template/agents ./
```

每个 agent 必须包含 `agent.json` 文件：

```json
{
  "id": "阿工",
  "name": "阿工",
  "description": "专门输出文件的智能体",
  "avatar": "📄",
  "tool_permissions": {
    "mode": "whitelist",
    "allowed": ["read_file", "write_file", "shell", ...],
    "denied": []
  },
  "metadata": {
    "version": "1.0.0"
  }
}
```

### 第四步：启动服务

```bash
# 基本启动
./target/release/at serve --settings .at/settings.json

# 带调试日志启动
RUST_LOG=debug ./target/release/at serve --settings .at/settings.json

# 使用环境变量指定配置文件
export AT_SETTINGS=.at/settings.json
./target/release/at serve

# 后台运行并记录日志
RUST_LOG=info ./target/release/at serve --settings .at/settings.json 2>&1 | tee at.log &
```

启动成功后会看到：

```
Settings path: .at/settings.json
Loaded settings from: .at/settings.json
Host: 127.0.0.1
Port: 9090
Workspace: .at/../
Starting ArtifactTrace WebSocket API server at 127.0.0.1:9090/ws
```

### 第五步：访问界面

| 地址 | 说明 |
|------|------|
| http://127.0.0.1:9090 | 前端界面 |
| ws://127.0.0.1:9090/ws | WebSocket API |
| http://127.0.0.1:9090/health | 健康检查 |

**验证服务是否正常：**

```bash
# 健康检查
curl http://127.0.0.1:9090/health
# 返回：{"service":"artifacttrace-api","status":"ok","version":"0.3.0"}

# 测试 WebSocket API（需要 wscat 或类似工具）
# 安装：npm install -g wscat
wscat -c ws://127.0.0.1:9090/ws
# 连接后发送：{"type":"agents.list","id":"test","payload":{}}
```

## CLI 命令

```bash
# 查看帮助
./target/release/at --help

# 初始化工作区（创建必要的目录结构）
./target/release/at init [PATH]
./target/release/at init ./workspace

# 任务管理
./target/release/at task create --title "任务标题"
./target/release/at task list
./target/release/at task show <task_id>

# 运行管理
./target/release/at run create --task <task_id> --agent <agent_id>
./target/release/at run start <run_id>
./target/release/at run status <run_id>
./target/release/at run list [--task <task_id>]

# 查看 trace
./target/release/at trace <run_id>

# 启动服务
./target/release/at serve --settings .at/settings.json
./target/release/at serve -H 0.0.0.0 -p 8080
```

## Trace 查看与调试

每次 Run 执行都会生成详细的 trace 记录，用于追踪执行过程和调试。

### Trace 存储位置

```
tasks/{task_name}/.at/run/{run_id}/
├── trace.jsonl    # 完整的执行 trace（JSONL 格式）
└── SUMMARY.txt    # 执行摘要（人类可读格式）
```

**示例：**

```
tasks/
└── 04-08-列出文件/
    └── .at/
        └── run/
            ├── run_20260408_051109_9f0a/
            │   ├── trace.jsonl
            │   └── SUMMARY.txt
            └── run_20260408_051742_9e46/
                ├── trace.jsonl
                └── SUMMARY.txt
```

### 查看 Trace

**命令行方式：**

```bash
# 使用 CLI 命令查看
./target/release/at trace run_20260408_051742_9e46

# 查看 trace 原始数据（JSON 格式化）
cat tasks/04-08-列出文件/.at/run/run_20260408_051742_9e46/trace.jsonl | jq .

# 查看执行摘要
cat tasks/04-08-列出文件/.at/run/run_20260408_051742_9e46/SUMMARY.txt

# 只看特定事件类型
cat tasks/04-08-列出文件/.at/run/run_20260408_051742_9e46/trace.jsonl | jq 'select(.event_type == "tool_call_completed")'
```

**前端方式：**

1. 打开 Task 详情页面
2. 点击 Run 记录查看执行过程
3. 可以看到每个工具调用的输入输出

### Trace 事件类型

| 事件 | 说明 |
|------|------|
| `run_started` | Run 开始执行 |
| `run_completed` | Run 成功完成 |
| `run_failed` | Run 执行失败 |
| `run_cancelled` | Run 被取消 |
| `model_call_started` | LLM 调用开始 |
| `model_call_completed` | LLM 调用完成（含 token 用量、耗时） |
| `model_call_failed` | LLM 调用失败 |
| `tool_call_started` | 工具调用开始（含参数） |
| `tool_call_completed` | 工具调用完成（含结果、读写文件） |
| `tool_call_failed` | 工具调用失败 |
| `file_changed` | 文件变化事件 |

### Trace 事件结构

每个 trace 事件包含以下字段：

```json
{
  "event_id": "evt_xxx",
  "event_type": "tool_call_completed",
  "timestamp": 1775624587255,
  "run_id": "run_20260408_051742_9e46",
  "step_id": "step_001",
  "agent_id": "阿工",
  "task_id": "04-08-列出文件",
  "content": "...",
  "tool_calls": [...],
  "head": {
    "outputs": [...],
    "status": "success",
    "duration_ms": 1234,
    "token_usage": { "input": 100, "output": 50 }
  }
}
```

### 文件追踪

`tool_call_completed` 事件会记录文件操作：

```json
{
  "event_type": "tool_call_completed",
  "tail": {
    "inputs": [
      { "data_type": "file", "data_id": "src/main.rs", "ref_type": "read" }
    ]
  },
  "head": {
    "outputs": [
      { "data_type": "file", "data_id": "src/main.rs", "ref_type": "modify" }
    ]
  }
}
```

**ref_type 说明：**

- `read` - 读取文件
- `write` - 写入新文件
- `modify` - 修改已有文件

## MCP 服务器配置（可选）

ArtifactTrace 支持 MCP (Model Context Protocol) 服务器扩展工具能力。

**示例：配置 Playwright 浏览器自动化**

```json
{
  "mcpServers": [
    {
      "name": "localweb",
      "transport": {
        "type": "stdio",
        "command": "npx",
        "args": [
          "@playwright/mcp@latest",
          "--cdp-endpoint",
          "http://127.0.0.1:9223"
        ],
        "env": {}
      },
      "enabled": true
    }
  ]
}
```

使用前需要：

1. 安装 Node.js 和 npx
2. 启动 Chrome 并开启远程调试：
   ```bash
   # macOS
   /Applications/Google\ Chrome.app/Contents/MacOS/Google\ Chrome --remote-debugging-port=9223

   # Linux
   google-chrome --remote-debugging-port=9223
   ```

## 常见问题

### 1. 前端显示"无可用 agent"

- 确保 `agents/` 目录在工作区根目录下
- 每个 agent 目录必须包含 `agent.json` 文件
- 检查 `workspacePath` 配置是否正确

### 2. WebSocket 连接失败

- 确认服务已启动：`curl http://127.0.0.1:9090/health`
- 检查端口是否被占用：`lsof -i :9090`
- 确认前端访问的端口与配置一致

### 3. LLM 调用失败

- 检查 `modelProviders` 配置中的 `baseUrl` 和 `apiKey`
- 确认 API 地址可访问
- 查看服务日志获取详细错误信息

## Changelog

### v0.3.0 (2026-04-08)

**流式进度优化**
- 新增 `tool_call_chunk` 事件类型，实时显示工具调用构造进度
- 前端显示 "🔧 正在构造 tool_name..." 进度提示
- 修复 LLM 流式响应时显示空消息气泡的问题

**Tool Call ID 优化**
- 使用 UUID 作为 `tool_call_id`，避免重复 ID 导致的进度消息重复

**LLM 流式修复**
- 修复 OpenAI 流式调用超时错误（移除 total timeout，保留 connect_timeout）
- 增强大文件场景下的上下文管理，避免溢出问题

**前端改进**
- Task 列表页改进浏览体验
- 编辑器多标签页优化
- 文件树交互改进

---

### v0.2.0 (2026-04-07)

**架构优化**
- 实现 Five-Layer Context Architecture，将 prompt 分层构建：
  - Layer 1: 身份规则 (AGENTS.md + TOOLS.md)
  - Layer 2: 历史摘要 (History Summary)
  - Layer 3: 近期历史 (Recent History)
  - Layer 4: 当前环境 (Working Directory + UI Context)
  - Layer 5: 用户问题 (User Message)
- Active File 注入格式改为 JSON fenced code block，避免嵌套内容问题

**Trace 优化**
- 修复 `tool_call_completed` trace 记录不完整的问题
- 现在正确记录 `input_files`（读取的文件）、`output_files`（写入的文件）、`modified_files`（修改的文件）
- 支持正确的 `ref_type`: `read`, `write`, `modify`

**跨平台支持**
- 添加 Windows 编译支持 (`x86_64-pc-windows-gnu`)
- Shell 工具适配跨平台：Unix 用 `sh -c`，Windows 用 `cmd /C`
- 修复 `process_group` 等 Unix 特有 API 的跨平台兼容性

**前端改进**
- 文件树添加 VSCode 风格的垂直缩进线
- 文件图标与目录箭头对齐
- 修复嵌套文件夹显示问题

**集成能力**
- 初步支持 Chrome 浏览器 skill（远程调试协议）
- stdio 模式的 MCP client，支持工具动态注册

---

### v0.1.0 (2026-03)

**初始版本**
- 基础 Agent / Task / Run / Step 执行模型
- WebSocket API 支持
- 基本的 trace 记录
- 前端 React 应用
