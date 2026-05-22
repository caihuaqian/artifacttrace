# externalAgentsApi.md - External Agent API

## 概述

External Agent API 提供外部智能体的管理、控制、消息发送等功能。外部智能体是通过 `runner.sh` 接口集成的第三方 AI Agent（如 Claude Code、Cursor、Windsurf 等），与内置智能体独立运行，支持异步队列执行。

外部智能体的核心特点：
- **异步队列执行**：所有命令（init/send/status/takeover/update_context）通过队列排队执行
- **SESSION_ID 关联**：每个外部智能体实例通过 SESSION_ID 瑞定队列，保证顺序执行
- **标准接口**：通过 `runner.sh` 五种命令与外部智能体通信
- **事件推送**：完成后推送特定事件（takeover_completed、status_completed 等）

---

## API 列表

| API | 说明 |
|-----|------|
| `external_agents.list_templates` | 获取可用模板列表 |
| `external_agents.list` | 获取已初始化的外部智能体列表 |
| `external_agents.init` | 初始化外部智能体会话 |
| `external_agents.status` | 查询会话状态 |
| `external_agents.update_context` | 更新智能体上下文 |
| `external_agents.takeover` | 接管智能体会话 |
| `external_agents.delete` | 删除外部智能体实例 |

---

## external_agents.list_templates

获取可用的外部智能体模板列表（如 claude-code、cursor 等）。

### 请求

```json
{
  "type": "external_agents.list_templates",
  "payload": {}
}
```

### 响应

```json
{
  "type": "external_agents.list_templates",
  "payload": {
    "templates": [
      {
        "id": "claude-code",
        "name": "Claude Code",
        "runner_path": "/path/to/claude-code-runner.sh",
        "capabilities": ["cli", "web"]
      },
      {
        "id": "cursor",
        "name": "Cursor",
        "runner_path": "/path/to/cursor-runner.sh",
        "capabilities": ["web"]
      }
    ]
  }
}
```

### 数据结构

```typescript
interface ExternalAgentTemplate {
  id: string;              // 模板 ID（如 "claude-code"）
  name?: string;           // 显示名称
  runner_path: string;     // runner.sh 路径
  capabilities?: string[]; // 能力标签
}
```

---

## external_agents.list

获取当前 Task 下已初始化的外部智能体列表，包括运行状态和队列信息。

### 请求

```json
{
  "type": "external_agents.list",
  "payload": {
    "task_id": "05-13-织语2"
  }
}
```

### 响应

```json
{
  "type": "external_agents.list",
  "payload": {
    "agents": [
      {
        "agent_id": "akou",
        "template_id": "claude-code",
        "agent_type": "cli",
        "status": "ready",
        "last_run_id": "run_20260513_xxxx",
        "last_session_id": "session_abc123",
        "last_run_summary": "完成了代码重构任务...",
        "session_id": "session_abc123",
        "is_running": false,
        "queue_length": 0,
        "queue_items": []
      }
    ],
    "count": 1
  }
}
```

### 数据结构

```typescript
interface InitializedExternalAgent {
  agent_id: string;          // 实例 ID
  template_id: string;       // 使用的模板
  agent_type: string;        // 'cli' | 'web'
  status: string;            // 'uninitialized' | 'ready'
  last_run_id?: string;      // 最近一次 Run ID
  last_session_id?: string;  // SESSION_ID
  last_run_summary?: string; // 最近执行摘要
  session_id?: string;       // 当前 SESSION_ID（队列 key）
  is_running: boolean;       // 是否正在执行
  queue_length: number;      // 队列长度
  queue_items: QueuedRequestInfo[]; // 队列中的请求
}

interface QueuedRequestInfo {
  request_id: string;        // 请求 ID
  command: string;           // 'send' | 'update_context' | 'takeover' | 'status'
  enqueued_at_ms: number;    // 入队时间戳
  prompt_summary?: string;   // 仅 send 有
}
```

---

## external_agents.init

初始化外部智能体会话，创建 SESSION_ID 并准备执行环境。

### 请求

```json
{
  "type": "external_agents.init",
  "payload": {
    "task_id": "05-13-织语2",
    "agent_id": "akou"
  }
}
```

### 响应

```json
{
  "type": "external_agents.init",
  "payload": {
    "success": true,
    "session_id": "session_abc123",
    "run_id": "run_20260513_init_xxx"
  }
}
```

### 执行流程

1. 请求入队 ExternalAgentQueue（基于新生成的 SESSION_ID）
2. Worker 监听 Notify，取出请求执行
3. PTY 执行 `runner.sh init`
4. 从 `output/return.json` 读取 SESSION_ID
5. 推送 `external_agent_initialized` 事件
6. 更新 SessionYaml 配置文件

---

## external_agents.status

查询外部智能体会话状态，返回当前会话是否可接管等信息。

### 请求

```json
{
  "type": "external_agents.status",
  "payload": {
    "task_id": "05-13-织语2",
    "agent_id": "akou"
  }
}
```

### 响应（立即返回）

```json
{
  "type": "external_agents.status",
  "payload": {
    "status": "queued",
    "queue_id": "req_xxx",
    "message": "请求已入队，等待执行"
  }
}
```

### 完成事件（异步推送）

```json
{
  "type": "external_agent_status_completed",
  "payload": {
    "task_id": "05-13-织语2",
    "agent_id": "akou",
    "run_id": "run_20260513_status_xxx",
    "status": "success",
    "message": "Session is running",
    "session_status": "running",
    "can_takeover": true
  }
}
```

### 数据结构

```typescript
interface ExternalAgentRunnerResult {
  status: string;           // 'success' | 'failed'
  message?: string;         // 结果消息
  session_status?: string;  // 'running' | 'idle' | 'stopped'
  can_takeover?: boolean;   // 是否可接管
}
```

---

## external_agents.update_context

更新外部智能体的上下文信息，同步当前任务状态。

### 请求

```json
{
  "type": "external_agents.update_context",
  "payload": {
    "task_id": "05-13-织语2",
    "agent_id": "akou",
    "context_update": "当前任务进展：已完成 80%，剩余测试工作..."
  }
}
```

### 参数说明

| 参数 | 必填 | 说明 |
|------|------|------|
| `task_id` | 是 | Task ID |
| `agent_id` | 是 | 外部智能体 ID |
| `context_update` | 否 | 上下文更新内容（可选，默认使用 History Summary） |
| `history_summary` | 否 | Layer 2 历史摘要（可选） |
| `recent_conversation` | 否 | Layer 3 最近对话（可选） |

### 响应（立即返回）

```json
{
  "type": "external_agents.update_context",
  "payload": {
    "status": "queued",
    "queue_id": "req_xxx"
  }
}
```

### 完成事件（异步推送）

```json
{
  "type": "external_agent_update_context_completed",
  "payload": {
    "task_id": "05-13-织语2",
    "agent_id": "akou",
    "run_id": "run_20260513_update_xxx",
    "status": "success",
    "message": "Context updated successfully"
  }
}
```

---

## external_agents.takeover

接管外部智能体会话，返回接管 URL 或命令。

### 请求

```json
{
  "type": "external_agents.takeover",
  "payload": {
    "task_id": "05-13-织语2",
    "agent_id": "akou"
  }
}
```

### 响应（立即返回）

```json
{
  "type": "external_agents.takeover",
  "payload": {
    "status": "takeover_started",
    "run_id": "run_20260513_takeover_xxx",
    "session_id": "session_abc123",
    "message": "接管已启动，等待完成..."
  }
}
```

### 完成事件（异步推送）

```json
{
  "type": "external_agent_takeover_completed",
  "payload": {
    "task_id": "05-13-织语2",
    "agent_id": "akou",
    "run_id": "run_20260513_takeover_xxx",
    "status": "takeover_ready",
    "takeover_type": "web",
    "takeover_url": "https://cursor.sh/takeover/xxx",
    "takeover_command": null
  }
}
```

或 CLI 类型：

```json
{
  "type": "external_agent_takeover_completed",
  "payload": {
    "task_id": "05-13-织语2",
    "agent_id": "akou",
    "run_id": "run_20260513_takeover_xxx",
    "status": "takeover_ready",
    "takeover_type": "cli",
    "takeover_url": null,
    "takeover_command": "claude-code takeover --session session_abc123"
  }
}
```

### 数据结构

```typescript
interface TakeoverStartedResult {
  status: string;      // 'takeover_started'
  run_id: string;
  session_id?: string;
  message?: string;
}

interface TakeoverCompletedEvent {
  type: 'external_agent_takeover_completed';
  task_id: string;
  agent_id: string;
  run_id: string;
  status: string;      // 'takeover_ready'
  takeover_type?: string;  // 'web' | 'cli'
  takeover_url?: string;   // Web 类型返回 URL
  takeover_command?: string; // CLI 类型返回命令
}
```

### 前端处理流程

1. 调用 `externalAgentsTakeover()` 获取 `takeover_started`
2. 设置 `pendingTakeoverAgentId` 等待事件
3. 监听 `external_agent_takeover_completed` 事件
4. 匹配 `agent_id` 后，复制 URL/命令到剪贴板
5. 显示成功提示

---

## external_agents.delete

删除外部智能体实例及其所有相关数据。

### 请求

```json
{
  "type": "external_agents.delete",
  "payload": {
    "task_id": "05-13-织语2",
    "agent_id": "akou"
  }
}
```

### 响应

```json
{
  "type": "external_agents.delete",
  "payload": {
    "deleted": true,
    "agent_id": "akou"
  }
}
```

### 删除事件（推送）

```json
{
  "type": "external_agent_deleted",
  "payload": {
    "task_id": "05-13-织语2",
    "agent_id": "akou",
    "agents": [...],  // 更新后的列表
    "count": 0
  }
}
```

---

## 事件订阅

### external_agent_created

初始化成功后推送，包含更新后的智能体列表。

```typescript
interface ExternalAgentCreatedEvent {
  type: 'external_agent_created';
  task_id: string;
  agent_id: string;
  template_id: string;
  status: string;
  agents: InitializedExternalAgent[];
  count: number;
}
```

### external_agent_initialized

init 命令完成后推送。

```typescript
interface ExternalAgentInitializedEvent {
  type: 'external_agent_initialized';
  task_id: string;
  agent_id: string;
  init_run_id: string;
  success: boolean;
  agents: InitializedExternalAgent[];
  count: number;
}
```

### external_agent_queue_updated

队列状态变化时推送（入队、出队、完成）。

```typescript
interface ExternalAgentQueueUpdatedEvent {
  type: 'external_agent_queue_updated';
  task_id: string;
  agents: InitializedExternalAgent[];
  count: number;
}
```

---

## 执行目录结构

根据命令类型，执行目录位置不同：

| 命令 | 目录 | stdio 输出 | 事件链 |
|------|------|-----------|-------|
| `init` | `.at/run/{runId}/` | ✓ | ✓ |
| `send` | `.at/run/{runId}/` | ✓ | ✓ |
| `update_context` | `.at/run/{runId}/` | ✓ | ✓ |
| `status` | `.at/external_agents/{agentId}/{runId}/` | ✗ | ✗ |
| `takeover` | `.at/external_agents/{agentId}/{runId}/` | ✗ | ✗ |

目录结构：

```
.at/
├── run/
│   └── run_20260513_xxx/     # init/send/update_context
│       ├── input/
│       │   ├── msg.md
│       │   ├── context_update.md
│       │   └── history_summary.md
│       ├── output/
│       │   ├── return.json
│       │   └── custom_env_vars.sh
│       ├── trace.jsonl       # 完整事件链
│       └── env.sh
│
├── external_agents/
│   └── akou/
│       ├── akou.yaml         # Session 配置
│       └── run_20260513_xxx/ # status/takeover
│           ├── input/
│           ├── output/
│           │   └── return.json
│           └── env.sh
```

---

## runner.sh 接口

外部智能体通过 `runner.sh` 标准接口与系统交互：

```bash
runner.sh <command> [options]

Commands:
  init         - 初始化会话，返回 SESSION_ID
  send         - 发送消息执行任务
  status       - 查询会话状态
  takeover     - 返回接管 URL/命令
  update-context - 更新智能体上下文

Environment (env.sh):
  RUN_ID, TASK_ID, AGENT_ID, SESSION_ID
  TASK_DIR, RUN_DIR, WORKSPACE_DIR
  MSG_FILE, HISTORY_FILE, CONTEXT_UPDATE_FILE

Output (output/return.json):
  {
    "runId": "...",
    "sessionId": "...",      // init 返回
    "status": "success",
    "message": "...",
    "takeoverType": "web",   // takeover 返回
    "takeoverUrl": "...",
    "takeoverCommand": "...",
    "sessionStatus": "running",  // status 返回
    "canTakeover": true
  }
```

---

## 前端调用示例

```typescript
import {
  externalAgentsList,
  externalAgentsStatus,
  externalAgentsTakeover,
  subscribeTakeoverCompleted,
  subscribeExternalAgentQueueUpdated,
} from '../services/agentApi';

// 获取外部智能体列表
const agents = await externalAgentsList(taskId);

// 查询状态（异步完成）
const statusResult = await externalAgentsStatus(taskId, agentId);
// 监听 status_completed 事件获取结果

// 接管会话
const takeoverResult = await externalAgentsTakeover(taskId, agentId);
// 监听 takeover_completed 事件获取 URL/命令

const unsubTakeover = subscribeTakeoverCompleted((event) => {
  if (event.takeover_type === 'web') {
    navigator.clipboard.writeText(event.takeover_url);
  } else {
    navigator.clipboard.writeText(event.takeover_command);
  }
});

// 监听队列变化
const unsubQueue = subscribeExternalAgentQueueUpdated((event) => {
  setAgents(event.agents);
});
```

---

## 队列机制说明

### 队列原理

每个外部智能体实例通过 SESSION_ID 维护独立队列：

```
ExternalAgentQueue
├── session_abc123 (akou)
│   ├── [req_1] send "请完成..."
│   ├── [req_2] status
│   └── [req_3] takeover
│
├── session_def456 (cursor-agent)
│   ├── [req_4] send "测试..."
│
└── ...
```

特点：
- **FIFO 顺序执行**：同一 SESSION 的请求按入队顺序执行
- **并发安全**：不同 SESSION 可并行执行
- **异步通知**：Worker 通过 Notify 监听队列变化

### 执行流程

1. 前端发送命令 → `enqueue_only()` 入队
2. 返回 `{status: "queued", queue_id: "xxx"}`
3. `Notify.notify_one()` 唤醒 Worker
4. Worker 从队列取出请求 → `dequeue_and_pre_register()`
5. PTY 执行 `runner.sh <command>`
6. 监控 `output/return.json` 获取结果
7. 推送完成事件 → `publish_raw_to_task()`
8. 标记完成 → `mark_completed()`
9. 再次唤醒下一个请求

---

## 注意事项

1. **异步执行**：所有命令立即返回 `queued` 状态，结果通过事件推送
2. **事件匹配**：使用 `agent_id` 匹配完成事件（而非 `run_id`）
3. **状态查询**：`status/takeover` 不写 trace.jsonl，不推送 run_started/run_completed
4. **目录隔离**：`status/takeover` 使用 `.at/external_agents/` 目录
5. **并发限制**：同一 SESSION 串行执行，不同 SESSION 可并行