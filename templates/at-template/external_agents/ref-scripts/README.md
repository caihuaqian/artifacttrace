# ref-scripts - 参考脚本库

本目录包含 runner.sh 可复用的 Python 脚本，用于解析 JSON 和输出 trace.jsonl。

---

## 文件列表

| 文件 | 功能 |
|------|------|
| `load_injection_plan.py` | 解析 injection_plan.json，加载文件内容 |
| `write_trace_events.py` | 写入 trace.jsonl 事件 |
| `write_return_json.py` | 写入 return.json 和 custom_env_vars.sh |

---

## 1. load_injection_plan.py

解析 `injection_plan.json` 并加载文件内容。

### 主要函数

```python
# inline 方式加载（用于嵌入到提示词）
load_files_inline(plan_path=None, cwd=None) -> str

# 获取需要上传的大文件列表
get_upload_files(plan_path=None, cwd=None) -> list

# 获取预估 token 数
get_estimated_tokens(plan_path=None) -> int
```

### 使用示例

**方式一：直接执行**

```bash
# 输出 inline 格式的文件内容
python3 load_injection_plan.py --inline

# 输出需要上传的文件列表
python3 load_injection_plan.py --upload-list

# 输出预估 token 数
python3 load_injection_plan.py --tokens
```

**方式二：作为 heredoc 使用**

```bash
# 在 runner.sh 中嵌入使用
injected_files=$(python3 << 'PYEOF'
import os
import sys
sys.path.insert(0, "/path/to/ref-scripts")
from load_injection_plan import load_files_inline
print(load_files_inline())
PYEOF
)
```

### 输出格式

**inline 输出：**
```
【TASK.md】
任务内容...

【src/main.rs】
文件内容...

【config.yaml - 手动添加】
配置内容...
```

**upload-list 输出：**
```
/Users/workspace/src/main.rs
/Users/workspace/data/large_file.json
```

---

## 2. write_trace_events.py

写入 trace.jsonl 事件，遵循 ArtifactTrace 的 DPML 模型。

### 主要函数

```python
# 写入 model_call_started 事件
write_model_call_started(
    model_call_id: str,
    prompt: str,
    algo_type: str = "external_call",
    algo_id: str = "unknown",
    session_id: str = None,
    has_thinking: bool = False
) -> dict

# 写入 model_call_completed 事件
write_model_call_completed(
    model_call_id: str,
    reply_content: str,
    thinking_content: str = None,  # 当前不写入 outputs，Rust DataType 尚未定义 thinking_chain
    start_timestamp: int = None,
    algo_type: str = "external_call",
    algo_id: str = "unknown",
    session_id: str = None
) -> dict

# 写入 model_call_failed 事件
write_model_call_failed(
    model_call_id: str,
    error_message: str,
    start_timestamp: int = None,
    algo_type: str = "external_call",
    algo_id: str = "unknown",
    session_id: str = None
) -> dict

# 根据事件类型写入相应事件
write_model_call_events(
    event_type: str,  # "started", "completed", "failed"
    ...
) -> list
```

### 使用示例

**方式一：直接执行**

```bash
# 写入 started 事件
python3 write_trace_events.py --started \
    --model-call-id "call_001" \
    --prompt "你好" \
    --algo-id "kimi_chat" \
    --session-id "xxx"

# 写入 completed 事件
python3 write_trace_events.py --completed \
    --model-call-id "call_001" \
    --reply "回复内容" \
    --start-ts 1700000000000

# 写入 failed 事件
python3 write_trace_events.py --failed \
    --model-call-id "call_001" \
    --error "timeout" \
    --start-ts 1700000000000
```

**方式二：作为 heredoc 使用**

```bash
# 在 runner.sh 中嵌入使用
MODEL_CALL_ID=$(uuidgen | tr '[:upper:]' '[:lower:]')
START_TS=$(date +%s%3N)

# ... 执行调用 ...

python3 << 'PYEOF'
import os
import sys
sys.path.insert(0, "/path/to/ref-scripts")
from write_trace_events import write_model_call_completed

write_model_call_completed(
    model_call_id=os.environ.get("MODEL_CALL_ID"),
    reply_content=os.environ.get("REPLY"),
    start_timestamp=int(os.environ.get("START_TS")),
    algo_id="kimi_chat",
    session_id=os.environ.get("SESSION_ID")
)
PYEOF
```

### TraceEvent 格式

Trace 事件必须能反序列化为 Rust `crates/core/src/trace_event::TraceEvent`。顶层 `event_id`、`event_type`、`timestamp`、`run_id` 是必需字段；外部 agent 的 model_call 事件还必须包含 `agent_id` 和 `model_call_id`。

DPML 中 `DpmlDataRef` 的 `data_type` 必须使用 Rust `DataType` 枚举值，例如 `user_input`、`text`、`file`、`context`、`artifact`。当前不能使用 `thinking_chain`、`references` 这类未定义值，否则 `TraceWatcher` 会反序列化失败。

**model_call_started：**
```json
{
  "event_id": "uuid",
  "event_type": "model_call_started",
  "timestamp": 1700000000000,
  "run_id": "run_xxx",
  "agent_id": "agent_xxx",
  "model_call_id": "call_xxx",
  "tail": {
    "inputs": [{"data_type": "user_input", ...}],
    "algorithm": {"algo_type": "external_call", "algo_id": "kimi_chat"},
    "configuration": {"session_id": "xxx", "has_thinking": false}
  }
}
```

**model_call_completed：**
```json
{
  "event_id": "uuid",
  "event_type": "model_call_completed",
  "timestamp": 1700000001000,
  "run_id": "run_xxx",
  "agent_id": "agent_xxx",
  "model_call_id": "call_xxx",
  "tail": {...},
  "head": {
    "outputs": [
      {
        "data_type": "text",
        "data_id": "call_xxx",
        "ref_type": "context_pass",
        "size": 100,
        "content": "回复内容"
      }
    ],
    "status": "success",
    "duration_ms": 1000
  }
}
```

**model_call_failed：**
```json
{
  "event_id": "uuid",
  "event_type": "model_call_failed",
  "timestamp": 1700000001000,
  "run_id": "run_xxx",
  "agent_id": "agent_xxx",
  "model_call_id": "call_xxx",
  "tail": {...},
  "head": {
    "outputs": [],
    "status": "failed",
    "duration_ms": 1000,
    "error": "timeout"
  }
}
```

---

## 3. write_return_json.py

写入 `return.json` 和 `custom_env_vars.sh`。

### 主要函数

```python
# 写入 return.json
write_return_json(
    status: str,  # "completed", "failed", "takeover_ready"
    message: str = None,
    duration_ms: int = 0,
    session_id: str = None,
    model_call_id: str = None,
    reply_content: str = None,
    takeover_type: str = None,
    takeover_command: str = None,
    takeover_url: str = None,
    session_status: str = None,
    last_run_id: str = None,
    can_takeover: bool = None,
    error: str = None
) -> dict

# 写入 custom_env_vars.sh（init 时使用）
write_custom_env_vars(
    env_vars: dict,  # 如 {"SESSION_ID": "xxx", "DEFAULT_MODEL": "gpt-5.5"}
    output_dir: str = None
) -> str
```

`status` 只允许 `completed`、`failed`、`takeover_ready` 三种取值。超时、阻塞等情况统一使用 `failed`，并在 `message` / `error` 中说明原因。

### 使用示例

**方式一：直接执行**

```bash
# 写入完成状态
python3 write_return_json.py --completed \
    --message "消息已发送" \
    --duration-ms 5000 \
    --model-call-id "model_ext_001"

# 写入失败状态
python3 write_return_json.py --failed \
    --message "执行失败" \
    --error "timeout"
```

**方式二：作为 heredoc 使用**

```bash
# init 时写入 custom_env_vars.sh
python3 << 'PYEOF'
import os
import sys
sys.path.insert(0, "/path/to/ref-scripts")
from write_return_json import write_custom_env_vars

write_custom_env_vars({
    "SESSION_ID": os.environ.get("_SESSION_ID"),
    "DEFAULT_MODEL": os.environ.get("DEFAULT_MODEL")
})
PYEOF

# 完成时写入 return.json
python3 << 'PYEOF'
import os
import sys
sys.path.insert(0, "/path/to/ref-scripts")
from write_return_json import write_return_json

write_return_json(
    status="completed",
    message="已完成 T-03",
    duration_ms=1200,
    model_call_id=os.environ.get("MODEL_CALL_ID"),
    session_id=os.environ.get("SESSION_ID")
)
PYEOF
```

### return.json 格式

```json
{
  "runId": "run_xxx",
  "sessionId": "xxx",
  "status": "completed",
  "message": "消息已发送",
  "duration_ms": 5000,
  "modelCallId": "model_ext_001",
  "replyContent": "外部智能体回复内容"
}
```

`modelCallId` 主要用于 `send` / `update-context`。`replyContent` 是可选冗余字段；最终回复必须以 `trace.jsonl` 的 `head.outputs` 为准，不能以 `return.json.replyContent` 作为权威来源。

### custom_env_vars.sh 格式

```bash
#!/bin/bash
# custom_env_vars.sh - 由 runner.sh init 生成
export SESSION_ID="xxx"
export DEFAULT_MODEL="gpt-5.5"
```

---

## 环境变量依赖

脚本默认从环境变量读取以下值：

| 变量 | 用途 |
|------|------|
| `RUN_ID` | Run ID |
| `AGENT_ID` | Agent ID |
| `RUN_DIR` | Run 目录路径（用于确定 trace.jsonl 位置） |
| `OUTPUT_DIR` | 输出目录（用于写入 return.json） |
| `INJECTION_PLAN_FILE` | injection_plan.json 路径 |
| `CWD` | 当前工作目录 |

---

## 注意事项

1. **trace.jsonl 必须及时写入**：不要等到最后才写，框架会实时监控
2. **事件必须是完整 JSON 行**：每行一个完整事件，不能跨行
3. **时间戳使用毫秒**：timestamp 字段使用毫秒级时间戳
4. **model_call_id 一致性**：started 和 completed/failed 的 model_call_id 必须相同
