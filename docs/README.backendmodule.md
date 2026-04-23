# ArtifactTrace Backend 模块说明

本文档说明 `./crates` 目录下各 Rust 模块的功能与职责。

## 目录结构

```
crates/
├── core/         # 核心对象定义
├── workspace/    # 工作区管理
├── trace/        # TraceEvent 生成与管理
├── llm/          # LLM Provider 抽象
├── executor/     # 执行引擎
├── indexer/      # Artifact 索引与搜索
├── api/          # WebSocket/HTTP API 层
└── cli/          # 命令行入口
```

## 模块说明

### 1. `core` - 核心对象定义

**职责**：定义系统中的核心数据结构和配置。

**主要内容**：
- **Agent** - 智能体定义、权限配置
- **Task** - 任务定义、状态管理
- **Run** - 执行实例、工作空间映射
- **Step** - 执行步骤（ToolCall/ModelCall）
- **ToolCall** - 工具调用请求与结果
- **ModelCall** - LLM 调用请求与响应
- **Artifact** - 产物定义与类型
- **TraceEvent** - 追踪事件（含 DPML 格式）
- **Settings** - 全局配置（API、模型、Token 等）

**依赖关系**：被所有其他模块依赖，是整个系统的基础层。

---

### 2. `workspace` - 工作区管理

**职责**：管理 workspace 目录结构、文件读写、路径解析。

**主要内容**：
- **Workspace/WorkspaceManager** - 工作区初始化、目录创建
- **FileReader/FileWriter** - 文件读写操作
- **PathResolver** - 路径解析（`workspace://`, `task://`, `run://` 等）
- **TodoParser** - TODO.md 解析
- **ArtifactRegistry** - 产物注册与追踪
- **TaskStatusManager** - 任务状态持久化

**依赖关系**：依赖 `core`，被 `executor`、`api` 依赖。

---

### 3. `trace` - TraceEvent 管理

**职责**：TraceEvent 生成、trace.jsonl 文件管理、事件流处理。

**主要内容**：
- **Tracer/FileTracer** - 追踪事件写入器
- 事件流管理与持久化

**依赖关系**：依赖 `core`，被 `executor`、`api` 依赖。

---

### 4. `llm` - LLM Provider 抽象

**职责**：提供 LLM 调用的抽象接口和具体实现。

**主要内容**：
- **LlmProvider trait** - LLM 后端抽象接口
- **OpenAiProvider** - OpenAI 兼容 API 实现
- **ChatMessage** - 消息结构（user/assistant/tool）
- **ToolDefinition/ToolCallRequest** - 工具定义与调用请求
- **TokenUsage** - Token 统计

**依赖关系**：独立模块，被 `executor`、`api` 依赖。

---

### 5. `executor` - 执行引擎

**职责**：Step 调度、ToolCall/ModelCall 执行、Agent Loop 实现。

**主要内容**：
- **RunExecutor** - Run 执行器
- **AgenticLoop** - Agent 循环执行引擎（LLM → 工具 → 循环）
- **ToolRegistry** - 工具注册与管理
- **Tool trait** - 工具接口定义
- **内置工具**：
  - `ReadFileTool` - 读文件
  - `WriteFileTool` - 写文件
  - `ApplyPatchTool` - 应用补丁
  - `ShellTool` - Shell 命令执行
  - `ListDirTool` - 目录列表
  - `MoveFileTool/DeleteFileTool` - 文件操作
  - `CallAgentTool` - 子智能体调用

**依赖关系**：依赖 `core`、`workspace`、`llm`、`trace`，是系统的执行核心。

---

### 6. `indexer` - Artifact 索引与搜索

**职责**：从 trace.jsonl 提取 artifact 信息，存储到 SQLite，支持搜索与追溯。

**主要内容**：
- **Indexer** - 索引器主入口
- **WorkspaceScanner** - 扫描 trace.jsonl 文件
- **ArtifactStore** - SQLite 存储（artifact/run/relation 表）
- **ArtifactRecord/RunRecord** - 数据记录结构

**依赖关系**：依赖 `core`，用于跨 workspace 的 artifact 查询。

---

### 7. `api` - WebSocket/HTTP API 层

**职责**：提供 WebSocket 实时通信接口和 HTTP REST API。

**主要内容**：
- **WebSocket 方法**：
  - `runs.start` - 创建并启动 Run
  - `runs.list` / `runs.get` - Run 查询
  - `tasks.list` / `tasks.subscribe` - Task 管理
  - `agents.list` / `agents.reload` - Agent 管理
  - `files.read` / `files.write` - 文件操作
  - `history.compact` - 历史压缩
- **HTTP 接口**：
  - `/health` - 健康检查
  - `/docs` - Chrome 文档管理
  - `/versions` - 版本历史
- **RunRegistry** - 运行实例管理
- **AgentRegistry** - Agent 缓存与管理
- **HistoryManager** - 历史 Summary 管理
- **FileWatcher** - 文件变化监听

**依赖关系**：依赖所有其他模块，是前后端通信的唯一入口。

---

### 8. `cli` - 命令行入口

**职责**：提供命令行工具 `at` 和客户端 `atc`。

**主要命令**：
- `at init` - 初始化工作区
- `at task create/list/show` - 任务管理
- `at run create/start/status/list` - Run 管理
- `at trace <run_id>` - 查看 trace
- `at serve` - 启动 WebSocket API 服务器
- `atc` - WebSocket 客户端（交互式 REPL）

**依赖关系**：依赖 `api`，是用户交互入口。

---

## 模块依赖关系图

```
                cli
                 │
                api
       ┌─────────┼─────────┬─────────┬─────────┐
       │         │         │         │         │
   executor  indexer  workspace   llm    history
       │         │         │         │
    ┌──┴──┐      │         │         │
    │     │      │         │         │
  trace  llm     │         │         │
    │            │         │         │
    └────────────┴─────────┴─────────┴─────── core
```

## 核心概念映射

| 前端术语 | 后端模块 | 数据结构 |
|---------|---------|---------|
| Task | `core::task` | `Task` |
| Run | `core::run` | `Run` |
| Agent | `core::agent` | `Agent` |
| Step | `core::step` | `Step` |
| Tool Call | `executor::runner` | `ToolCall` |
| Model Call | `executor::model_executor` | `ModelCall` |
| Artifact | `workspace::artifact` | `Artifact` |
| Trace Event | `core::trace_event` | `TraceEvent` |
| History Summary | `api::history` | `HistorySummary` |

## 快速导航

| 想要... | 查看模块 |
|--------|---------|
| 理解核心数据结构 | `core/src/*.rs` |
| 添加新工具 | `executor/src/runner/tools/*.rs` |
| 修改 WebSocket API | `api/src/ws/methods/*.rs` |
| 调整 LLM 调用 | `llm/src/provider.rs` |
| 管理文件路径 | `workspace/src/path_resolver.rs` |
| 理解追踪事件 | `core/src/trace_event/*.rs` |
| 添加命令行命令 | `cli/src/commands/*.rs` |