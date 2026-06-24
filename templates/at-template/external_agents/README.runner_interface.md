# External Agent Runner 接口规范

本文档定义了外部智能体 runner.sh 的接口规范，所有外部智能体实现必须遵循此规范。

## 0. 核心设计原则

### trace.jsonl 输出原则

**trace.jsonl 是用户可见的执行过程，会出现在外部智能体的对话框架中。**

| 命令 | 输出 trace.jsonl | 原因 |
|------|------------------|------|
| `init` | ❌ 不输出 | 后台创建 session，用户不参与 |
| `send` | ✅ 输出 | 用户对话过程，需要实时展示 |
| `update-context` | ✅ 输出 | 上下文同步是重要的模型调用，需要追踪 |
| `takeover` | ❌ 不输出 | 生成接管入口，用户只需要 URL/命令 |
| `status` | ❌ 不输出 | 简单查询，用户不关心执行过程 |

**send 和 update-context 命令需要输出 trace.jsonl。**

其他命令只输出 `$OUTPUT_DIR/return.json`，用于框架内部状态管理。

---

## 1. 文件结构

每个外部智能体模板必须包含以下文件：

```
{template_name}/
├── runner.sh            # 执行入口（必需）
├── agent.yaml           # Agent 配置（可选）
├── env.sh.template      # 环境变量模板（可选）
└── README.md            # 说明文档（推荐）
```

## 2. runner.sh 命令接口

runner.sh 必须支持以下五个命令：

| 命令 | 说明 | MVP |
|------|------|-----|
| `init` | 初始化会话 | ✅ 必需 |
| `send` | 发送消息 | ✅ 必需 |
| `update-context` | 更新上下文 | 可选 |
| `takeover` | 用户接管 | ✅ 必需 |
| `status` | 查询状态 | 可选 |

### 2.0 统一输出格式

所有命令均输出 `$OUTPUT_DIR/return.json`，采用统一结构：

```json
{
  "runId": "run_xxx",
  "sessionId": "session_xxx",
  "status": "completed | failed | takeover_ready",
  "message": "简要描述",
  "duration_ms": 5000,
  "modelCallId": "model_ext_001",
  "replyContent": "外部智能体回复内容（可选）",
  "error": "错误信息（失败时）"
}
```

基础字段：

| 字段 | 必需 | 说明 |
|------|------|------|
| `runId` | ✅ | 本次框架 Run ID |
| `sessionId` | ✅ | 外部智能体会话 ID；`init` 成功后必须返回 |
| `status` | ✅ | 执行状态 |
| `message` | ✅ | 简短执行摘要，供框架和用户界面展示 |
| `duration_ms` | ✅ | 执行耗时，单位毫秒 |
| `modelCallId` | send/update-context 必需 | 与 `trace.jsonl` 中的 `model_call_id` 保持一致 |
| `replyContent` | 可选 | 回复正文的冗余字段；最终回复必须以 `trace.jsonl` 的 `head.outputs` 为准 |
| `error` | 失败时必需 | 错误信息 |

`return.json` 不使用 `summary`、`fullMessagePath`、`fileUpdatesPath`、`artifactsDir`、`nextActionHint` 作为基础字段；如需产物输出，需另行确认扩展协议。

**status 取值：**

| 状态 | 说明 | 适用命令 |
|------|------|----------|
| `completed` | 执行成功 | init, send, update-context, status |
| `failed` | 执行失败 | 所有命令 |
| `takeover_ready` | 已生成接管入口 | takeover |

超时、阻塞、页面异常等失败情况均使用 `failed`，并通过 `message` 和 `error` 说明原因；`return.json.status` 不使用 `running`、`blocked`、`timeout`。

---

### 2.1 init

**用途：** 初始化新的对话会话，返回 SESSION_ID。

**调用：**
```bash
source $RUN_DIR/env.sh && runner.sh init
```

**输入：**
| 来源 | 变量 | 说明 |
|------|------|------|
| env.sh | `$AGENT_ID` | Agent 实例 ID |
| env.sh | `$AGENT_TEMPLATE_ID` | 模板 ID |
| env.sh | `$CUSTOM_ENV_VARS` | 用户自定义变量 |

**输出：**
| 文件 | 说明 | 必需 |
|------|------|------|
| `$OUTPUT_DIR/custom_env_vars.sh` | 持久化变量（含 SESSION_ID） | ✅ |
| `$OUTPUT_DIR/return.json` | 执行结果 | ✅ |
| `$RUN_DIR/trace.jsonl` | **不输出**（后台创建，用户不参与） | ❌ |

**custom_env_vars.sh：**
```bash
export SESSION_ID="cqv7j8s2kq"
export DEFAULT_MODEL="gpt-5.5"
```

**return.json：**
```json
{
  "runId": "run_20260428_120000_abcd",
  "sessionId": "cqv7j8s2kq",
  "status": "completed",
  "message": "会话已初始化",
  "duration_ms": 3000
}
```

---

### 2.2 send

**用途：** 向已有会话发送消息，获取回复。

**调用：**
```bash
source $RUN_DIR/env.sh && runner.sh send
```

**输入：**
| 来源 | 变量/文件 | 说明 |
|------|-----------|------|
| env.sh | `$SESSION_ID` | 会话 ID |
| env.sh | `$MSG_FILE` | 用户消息文件路径 |
| env.sh | `$UPLOAD_FILES` | 待上传文件列表，分号分隔（可选） |
| env.sh | `$HISTORY_SUMMARY_FILE` | 历史摘要（可选） |
| env.sh | `$RECENT_CONVERSATION_FILE` | 最近对话（可选） |

**输出：**
| 文件 | 说明 | 必需 |
|------|------|------|
| `$RUN_DIR/trace.jsonl` | model_call 事件流 | ✅ |
| `$OUTPUT_DIR/return.json` | 执行结果 | ✅ |

**return.json：**
```json
{
  "runId": "run_20260428_120500_ef12",
  "sessionId": "cqv7j8s2kq",
  "modelCallId": "model_ext_001",
  "status": "completed",
  "message": "已完成代码分析，发现了3个潜在问题...",
  "duration_ms": 5000,
  "replyContent": "已完成代码分析，发现了3个潜在问题..."
}
```

`replyContent` 可选；框架展示模型输出时必须读取 `trace.jsonl` 的 `model_call_completed.head.outputs`，不能以 `return.json.replyContent` 作为权威来源。

---

### 2.3 update-context

**用途：** 向已有会话注入上下文更新。

**调用：**
```bash
source $RUN_DIR/env.sh && runner.sh update-context
```

**输入：**
| 来源 | 变量/文件 | 说明 |
|------|-----------|------|
| env.sh | `$SESSION_ID` | 会话 ID |
| env.sh | `$HISTORY_SUMMARY_FILE` | 历史摘要文件路径 |
| env.sh | `$RECENT_CONVERSATION_FILE` | 最近完整对话文件路径 |

`update-context` 用于把 Layer 2/3 历史上下文同步到外部 agent 的已有 session。输入以 `$HISTORY_SUMMARY_FILE` 和 `$RECENT_CONVERSATION_FILE` 为准；不使用 `$CONTEXT_UPDATE_FILE` 作为协议输入。

**输出：**
| 文件 | 说明 | 必需 |
|------|------|------|
| `$RUN_DIR/trace.jsonl` | model_call 事件流（context_update 类型） | ✅ |
| `$OUTPUT_DIR/return.json` | 执行结果 | ✅ |

**return.json：**
```json
{
  "runId": "run_20260428_121000_gh34",
  "sessionId": "cqv7j8s2kq",
  "modelCallId": "model_ext_002",
  "status": "completed",
  "message": "上下文已同步：任务 T-03 完成，开始 T-04",
  "duration_ms": 1000,
  "replyContent": "上下文已同步"
}
```

---

### 2.4 takeover

**用途：** 生成用户接管入口。

**调用：**
```bash
source $RUN_DIR/env.sh && runner.sh takeover
```

**输入：**
| 来源 | 变量 | 说明 |
|------|------|------|
| env.sh | `$SESSION_ID` | 会话 ID |
| env.sh | `$AGENT_TYPE` | Agent 类型（cli/web） |

**输出：**
| 文件 | 说明 | 必需 |
|------|------|------|
| `$OUTPUT_DIR/return.json` | 执行结果 | ✅ |
| `$RUN_DIR/trace.jsonl` | **不输出**（后台同步，用户不参与） | ❌ |

**return.json（CLI 类型）：**
```json
{
  "runId": "run_20260428_121500_ij56",
  "sessionId": "cqv7j8s2kq",
  "status": "takeover_ready",
  "message": "请打开命令行，粘贴以下命令",
  "takeoverType": "cli",
  "takeoverCommand": "cd \"$WORKSPACE_DIR\" && claude --resume cqv7j8s2kq",
  "duration_ms": 500
}
```

**return.json（Web 类型）：**
```json
{
  "runId": "run_20260428_121500_ij56",
  "sessionId": "cqv7j8s2kq",
  "status": "takeover_ready",
  "message": "请打开浏览器，URL 已复制到剪贴板",
  "takeoverType": "web",
  "takeoverUrl": "https://kimi.moonshot.cn/chat/cqv7j8s2kq",
  "duration_ms": 500
}
```

**注意：** takeover 不写入 trace.jsonl。

---

### 2.5 status

**用途：** 查询会话当前状态。

**调用：**
```bash
source $RUN_DIR/env.sh && runner.sh status
```

**输入：**
| 来源 | 变量 | 说明 |
|------|------|------|
| env.sh | `$SESSION_ID` | 会话 ID |

**输出：**
| 文件 | 说明 | 必需 |
|------|------|------|
| `$OUTPUT_DIR/return.json` | 执行结果 | ✅ |
| `$RUN_DIR/trace.jsonl` | **不输出**（后台同步，用户不参与） | ❌ |

**return.json：**
```json
{
  "runId": "run_20260428_122000_kl78",
  "sessionId": "cqv7j8s2kq",
  "status": "completed",
  "message": "会话状态查询成功",
  "sessionStatus": "ready",
  "lastRunId": "run_20260428_120500_ef12",
  "lastSummary": "已完成代码分析",
  "canTakeover": true,
  "duration_ms": 200
}
```

**sessionStatus 取值：**
| 状态 | 说明 |
|------|------|
| `uninitialized` | 未初始化 |
| `ready` | 已就绪 |
| `running` | 正在执行 |
| `failed` | 上次执行失败 |

---

## 3. 核心原则

### 3.1 RUN_ID 与 SESSION_ID 分离

```
RUN_ID      = 本次框架 RUN 的 ID（每次执行生成）
SESSION_ID  = 外部智能体会话 ID（init 时创建，跨执行保持）
```

一个 session 可经历多次 RUN：
```
run_001 -> init -> session_a
run_002 -> send -> session_a
run_003 -> update-context -> session_a
```

### 3.2 大文本走文件

**推荐：** 通过 `$MSG_FILE`、`$HISTORY_SUMMARY_FILE`、`$RECENT_CONVERSATION_FILE` 传递内容

**不推荐：** 命令行参数传递长文本

原因：避免 shell escaping、支持长上下文、方便 trace。

---

## 4. Trace 事件规范

### 4.1 事件类型（send 命令）

| 事件类型 | 说明 | 必需 |
|----------|------|------|
| `model_call_started` | 开始执行 | ✅ |
| `model_call_completed` | 执行成功 | 成功时 |
| `model_call_failed` | 执行失败 | 失败时 |

### 4.2 事件字段

Trace 事件必须能反序列化为 `crates/core/src/trace_event::TraceEvent`。外部 agent 的 `send` / `update-context` 使用 `model_call_*` 事件。

顶层必需字段：

| 字段 | 说明 |
|------|------|
| `event_id` | UUID 字符串 |
| `event_type` | `model_call_started` / `model_call_completed` / `model_call_failed` |
| `timestamp` | 毫秒级 Unix 时间戳 |
| `run_id` | 本次 Run ID |
| `agent_id` | 外部 Agent ID |
| `model_call_id` | 本次模型/外部调用 ID，started/completed/failed 必须一致 |

DPML 字段要求：

| 字段 | 要求 |
|------|------|
| `tail` | model_call 事件必须包含；`tail.algorithm` 必须存在 |
| `tail.inputs` | 可为空数组；输入项如存在，必须包含 `data_type`、`data_id`、`ref_type` |
| `tail.configuration` | 可为空对象；建议包含 `session_id` |
| `head` | completed/failed 必须包含；started 不包含 |
| `head.status` | completed 使用 `success`，failed 使用 `failed` |
| `head.outputs` | completed 至少包含最终文本输出 |
| `head.outputs[].data_type` | 必须使用 Rust `DataType` 枚举值，如 `text`、`user_input`、`file`；不要使用未定义值 |
| `head.outputs[].data_id` / `ref_type` | 必须存在 |
| `head.outputs[].size` / `content` | `content` 承载文本内容，`size` 建议写入字符数 |
| `head.duration_ms` | completed/failed 建议写入 |
| `head.error` | failed 必须写入 |

当前 Rust `DataType` 不包含 `thinking_chain`、`references`。如果要输出最终回复，必须放在 `data_type: "text"` 的 output 中；参考资料等扩展格式需另行确认。

**started：**
```json
{
  "event_id": "uuid",
  "event_type": "model_call_started",
  "timestamp": 1700000000000,
  "run_id": "run_...",
  "agent_id": "...",
  "model_call_id": "model_ext_...",
  "tail": {
    "inputs": [
      {
        "data_type": "user_input",
        "data_id": "run_...",
        "ref_type": "prompt_injection",
        "size": 12,
        "content": "用户输入"
      }
    ],
    "algorithm": {"algo_type": "external_call", "algo_id": "{template_id}"},
    "configuration": {"session_id": "..."}
  }
}
```

**completed：**
```json
{
  "event_id": "uuid",
  "event_type": "model_call_completed",
  "timestamp": 1700000005000,
  "run_id": "run_...",
  "agent_id": "...",
  "model_call_id": "model_ext_...",
  "tail": {
    "inputs": [],
    "algorithm": {"algo_type": "external_call", "algo_id": "{template_id}"},
    "configuration": {"session_id": "..."}
  },
  "head": {
    "outputs": [
      {
        "data_type": "text",
        "data_id": "model_ext_...",
        "ref_type": "context_pass",
        "size": 18,
        "content": "外部智能体回复"
      }
    ],
    "status": "success",
    "duration_ms": 5000
  }
}
```

**failed：**
```json
{
  "event_id": "uuid",
  "event_type": "model_call_failed",
  "timestamp": 1700000005000,
  "run_id": "run_...",
  "agent_id": "...",
  "model_call_id": "model_ext_...",
  "tail": {
    "inputs": [],
    "algorithm": {"algo_type": "external_call", "algo_id": "{template_id}"},
    "configuration": {"session_id": "..."}
  },
  "head": {
    "outputs": [],
    "status": "failed",
    "duration_ms": 5000,
    "error": "错误信息"
  }
}
```

---

## 5. JSON 转义要求

- 每行必须是有效 JSON
- **禁止**未转义换行符
- 使用 Python `json.dumps()` 或 jq 转义

```bash
python3 -c "import json; print(json.dumps({'content': '$content'}, ensure_ascii=False))"
jq -n --arg c "$content" '{"content": $c}'
```

---

## 6. 错误处理

1. 使用 `set -e` 遇错即退
2. 写入 `$LOG_DIR/debug.log`
3. 返回非零退出码

---

## 7. Agent 类型

| 类型 | 说明 | 特点 |
|------|------|------|
| `cli` | 命令行工具 | 无浏览器，适合代码生成 |
| `web` | 浏览器自动化 | 需要 CDP endpoint，适合对话网站 |

**Web 类型注意：**
- 检测当前页面状态
- 使用 SESSION_ID 判断导航

---

## 8. registry.yaml 配置

```yaml
templates:
  - template_id: kimi_chat
    name: Kimi Chat
    description: Kimi 对话助手
    agent_type: web
    runner_path: external_agents/kimi-chat/runner.sh
    default_timeout_secs: 300
    custom_env_vars:
      - name: DEFAULT_MODEL
        description: 默认模型
        default: "moonshot-v1"
        required: false
    capabilities:
      - chat
      - long_context
```

---

## 9. 最佳实践

1. **trace_writer.py** 复用 Python 脚本处理 JSON
2. **检测状态** send 前检查页面，避免重复导航
3. **debug.log** 关键步骤写日志
4. **TIMEOUT_SECS** 使用超时变量
5. **跨平台** 用 awk 替代不兼容 sed
