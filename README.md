# ArtifactTrace (小蜗牛)

Trace-native runtime framework for AI/Agent workflows.

## WebSocket API

基于 JSON-RPC 风格的消息协议。

### 消息格式

**请求格式:**
```json
{
  "type": "方法名",
  "id": "请求ID（可选，用于匹配响应）",
  "payload": { ... }
}
```

**响应格式:**
```json
{
  "type": "方法名",
  "id": "请求ID",
  "success": true/false,
  "payload": { ... },
  "error": { "code": "...", "message": "..." },
  "timestamp": 毫秒时间戳
}
```

**事件推送格式（无 id）:**
```json
{
  "type": "事件类型",
  "payload": { ... },
  "timestamp": 毫秒时间戳
}
```

---

## runs.start - 启动/创建并执行 Run

合并了原有的 `runs.create` 和 `runs.start`，支持两种模式：

### 模式 1：启动已有 Run

```json
{
  "type": "runs.start",
  "id": "req_001",
  "payload": {
    "run_id": "run_20260330_abc123"
  }
}
```

### 模式 2：创建新 Run 并启动

```json
{
  "type": "runs.start",
  "id": "req_002",
  "payload": {
    "task_id": "03-30-testtask",
    "agent_id": "小蜗牛",
    "inputs": {
      "prompt": "你的工作目录是哪个?"
    }
  }
}
```

**参数说明:**

| 参数 | 类型 | 必填 | 说明 |
|------|------|------|------|
| `run_id` | string | 模式1必填 | 已有 Run 的 ID，直接启动执行 |
| `task_id` | string | 模式2必填 | Task ID，用于创建新 Run |
| `agent_id` | string | 模式2必填 | Agent ID，执行该 Run 的 Agent |
| `inputs` | object | 可选 | 输入参数，会作为用户消息传入 Agent |

**响应示例:**

```json
{
  "type": "runs.start",
  "id": "req_002",
  "success": true,
  "payload": {
    "run_id": "run_20260330_xyz789",
    "status": "running",
    "task_id": "03-30-testtask",
    "agent_id": "小蜗牛"
  },
  "timestamp": 1712278400000
}
```

---

## 其他 API 方法

### Task 相关

| 方法 | 说明 |
|------|------|
| `tasks.list` | 列出所有 Task |
| `tasks.create` | 创建新 Task |
| `tasks.get` | 获取 Task 详情 |
| `tasks.update` | 更新 Task |
| `tasks.delete` | 删除 Task |

### Agent 相关

| 方法 | 说明 |
|------|------|
| `agents.list` | 列出所有 Agent |
| `agents.create` | 创建新 Agent |
| `agents.get` | 获取 Agent 详情 |
| `agents.update` | 更新 Agent |
| `agents.delete` | 删除 Agent |

### Run 相关

| 方法 | 说明 |
|------|------|
| `runs.list` | 列出所有 Run（可按 task_id 过滤） |
| `runs.get` | 获取 Run 详情 |
| `runs.start` | 创建/启动并执行 Run |
| `runs.stop` | 停止正在执行的 Run |
| `runs.delete` | 删除 Run |

### Step 相关

| 方法 | 说明 |
|------|------|
| `steps.list` | 列出 Run 的所有 Step |
| `steps.get` | 获取 Step 详情 |

### Artifact 相关

| 方法 | 说明 |
|------|------|
| `artifacts.list` | 列出 Run 的所有 Artifact |
| `artifacts.get` | 获取 Artifact 详情 |

### Trace 相关

| 方法 | 说明 |
|------|------|
| `trace.get` | 获取 Run 的完整 Trace |
| `trace.subscribe` |订阅 Trace 实时推送 |
| `trace.unsubscribe` |取消订阅 |

---

## 事件推送

服务端主动推送的事件类型：

| 事件类型 | 说明 |
|----------|------|
| `run.started` | Run 开始执行 |
| `run.completed` | Run 执行完成 |
| `run.failed` | Run 执行失败 |
| `step.started` | Step 开始执行 |
| `step.completed` | Step 执行完成 |
| `step.failed` | Step 执行失败 |
| `trace.event` | TraceEvent 实时推送 |

---

## 快速开始

1. 启动服务端:
```bash
cd artifacttrace
cargo run --bin at-server
```

2. 连接 WebSocket:
```
ws://localhost:8080/ws
```

3. 发送消息启动 Run:
```json
{
  "type": "runs.start",
  "payload": {
    "task_id": "03-30-testtask",
    "agent_id": "小蜗牛",
    "inputs": {
      "prompt": "你好，请介绍一下你自己"
    }
  }
}
```