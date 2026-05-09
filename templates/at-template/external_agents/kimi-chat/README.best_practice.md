# Kimi Chat 最佳实践

本文档记录 kimi-chat runner.sh 开发过程中发现的关键问题和解决方案。

## 1. 回复完成检测

### 问题

原实现用"思考已完成"数量变化或文本长度稳定来判断回复是否完成，不可靠：

```bash
# ❌ 不可靠的方式
thinking_count=$(pw_cli eval "() => {...match(/思考已完成/g)...}")
text_len=$(pw_cli eval "() => document.body.innerText.length")

if [[ "$thinking_count" -gt "$last_thinking_count" || "$text_len" -gt "$last_text_len" ]]; then
  # 还在生成...
fi
```

### 解决方案

检测 `.icon-button` 数量。回复过程中 icon-button 数量为 0，完成后才出现。

```bash
# ✅ 可靠的方式
has_actions=$(pw_cli eval "() => {
  const segments = document.querySelectorAll('.segment-content');
  const lastSegment = segments[segments.length - 1];
  const iconButtons = lastSegment.querySelectorAll('.icon-button');
  return iconButtons.length > 0 ? String(iconButtons.length) : '0';
}" ...)

if [[ "$has_actions" -gt 0 ]]; then
  # 回复完成
fi
```

## 2. 回复内容提取

### 问题

原实现用 `querySelector('.markdown-container')` 获取回复，但 Kimi 的 DOM 结构里有两个 `.markdown-container`：

```javascript
// ❌ 错误方式：返回第一个匹配（思维链）
const markdownContainer = contentBox.querySelector('.markdown-container');
```

### Kimi DOM 结构

```
.segment-content-box
├── .container-block
│   └── .markdown-container.toolcall-content-text  # 思维链 ❌
└── .markdown-container                              # 实际回复 ✅
```

`querySelector` 返回第一个匹配，即 `.container-block` 内的思维链。

### 解决方案

用 `:scope >` 选择器获取直接子元素：

```javascript
// ✅ 正确方式：获取直接子元素的 markdown-container
const contentBox = lastSegment.querySelector('.segment-content-box');
const markdownContainer = contentBox.querySelector(':scope > .markdown-container');
const replyContent = markdownContainer ? markdownContainer.innerText : '';
```

## 3. Trace 事件写入时机

### 问题

原实现回复完成后一次性写入 `started` + `completed`：

```python
# ❌ 错误：started 和 completed 一起写
with open(trace_file, "a") as f:
    f.write(json.dumps(started_event) + "\n")
    f.write(json.dumps(completed_event) + "\n")
```

### 解决方案

发送消息后立即写入 `model_call_started`，回复完成后再写入 `model_call_completed`：

```bash
# 发送消息前记录开始时间
export _START_TS=$(get_timestamp_ms)

# 发送消息
pw_cli fill "getByRole('textbox')" "$prompt" --submit

# ✅ 立即写入 started
python3 << 'PYEOF'
# 写入 model_call_started 到 trace.jsonl
PYEOF

# 等待回复完成...
while ...; do sleep 1; done

# 提取回复内容
reply_content=$(...)

# ✅ 完成后写入 completed
python3 << 'PYEOF'
# 写入 model_call_completed 到 trace.jsonl
PYEOF
```

这样框架可以实时追踪进度，前端可以显示"正在生成"状态。

## 4. 完整实现示例

```bash
cmd_send() {
  local start_ts=$(get_timestamp_ms)
  export _START_TS="$start_ts"
  export _SESSION_ID="$session_id"
  export _PROMPT="$prompt"

  # 发送消息
  pw_cli fill "getByRole('textbox')" "$full_prompt" --submit

  # 立即写入 model_call_started
  python3 << 'PYEOF'
import json, os, uuid
trace_file = os.environ.get("RUN_DIR") + "/trace.jsonl"
started_event = {
    "event_id": str(uuid.uuid4()),
    "event_type": "model_call_started",
    "timestamp": int(os.environ.get("_START_TS")),
    ...
}
with open(trace_file, "a") as f:
    f.write(json.dumps(started_event, ensure_ascii=False) + "\n")
PYEOF

  # 等待回复完成（检测 icon-button）
  while [[ $waited -lt $max_wait ]]; do
    icon_count=$(pw_cli eval "...iconButtons.length..." | ...)
    if [[ "$icon_count" -gt 0 ]]; then break; fi
    sleep 1
  done

  # 提取回复（用 :scope > 选择器）
  reply_content=$(pw_cli eval "() => {
    const contentBox = lastSegment.querySelector('.segment-content-box');
    const md = contentBox.querySelector(':scope > .markdown-container');
    return md ? md.innerText.trim() : '';
  }" | ...)

  # 写入 model_call_completed
  python3 << 'PYEOF'
...
with open(trace_file, "a") as f:
    f.write(json.dumps(completed_event, ensure_ascii=False) + "\n")
PYEOF
}
```