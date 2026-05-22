# GPT Chat 最佳实践

本文档记录 gpt-chat runner.sh 开发过程中发现的关键问题和解决方案。

## 1. 回复完成检测

### 问题

原实现只用 `stop-button` 可见性判断回复完成，但 ChatGPT **生成图片时 stop-button 可能短暂消失**，导致误判为完成。

### 解决方案

使用**双重条件检测**：stop-button 不可见 + 内容长度稳定，两者需连续满足 3 次以上。

```bash
# ✅ 可靠的方式（双重条件）
local last_len=0
local stable_count=0
local stop_btn_disappeared_count=0

while [[ $waited -lt $max_wait ]]; do
  # 检测 stop-button
  stop_btn_visible=$(pw_cli eval "() => {
    const stopBtn = document.querySelector('button[data-testid=\"stop-button\"]');
    return stopBtn && stopBtn.isVisible() ? 'true' : 'false';
  }" | ...)

  # 检测内容长度
  current_len=$(pw_cli eval "() => {
    const assistantMsgs = document.querySelectorAll('[data-testid=\"assistant-message\"]');
    return String(assistantMsgs[assistantMsgs.length - 1].textContent.length);
  }" | ...)

  # 计数逻辑
  if [[ "$stop_btn_visible" == "false" ]]; then
    stop_btn_disappeared_count=$((stop_btn_disappeared_count + 1))
  else
    stop_btn_disappeared_count=0
  fi

  if [[ "$current_len" == "$last_len" ]] && [[ "$current_len" -gt 10 ]]; then
    stable_count=$((stable_count + 1))
  else
    stable_count=0
    last_len="$current_len"
  fi

  # 完成条件：双重条件连续满足
  if [[ $stop_btn_disappeared_count -ge 3 ]] && [[ $stable_count -ge 3 ]]; then
    break
  fi

  sleep 1
done
```

### 状态变化图

```text
用户发送 → stop-button 出现 → 正在生成...
                              ↓
                         生成图片 → stop-button 短暂消失（误判风险）
                              ↓
                         图片完成 → stop-button 继续/消失
                              ↓
                         全部完成 → stop-button 消失 → 内容稳定 → 判断完成
```

## 2. 回复内容提取

### ChatGPT DOM 结构

```
[data-testid="assistant-message"]
  └── .markdown  (回复内容)
```

### 提取方法

优先使用 `[data-testid="assistant-message"]` 选择器，获取最后一个：

```javascript
const assistantMsgs = document.querySelectorAll('[data-testid="assistant-message"]');
if (assistantMsgs.length > 0) {
  return assistantMsgs[assistantMsgs.length - 1].textContent.trim();
}
```

备选方案：
- `article .markdown`（部分页面）
- `div[data-message-author-role="assistant"]`

## 3. Trace 事件写入时机

### 问题

回复完成后一次性写入 `started` + `completed`，框架无法实时追踪进度。

### 解决方案

发送消息后立即写入 `model_call_started`，回复完成后再写入 `model_call_completed`：

```bash
# 发送消息前记录开始时间
export _START_TS=$(get_timestamp_ms)

# 发送消息
pw_cli fill "#prompt-textarea" "$prompt"
pw_cli click "button[data-testid=\"send-button\"]"

# ✅ 立即写入 started
python3 << 'PYEOF'
# 写入 model_call_started 到 trace.jsonl
PYEOF

# 等待回复完成（检测 stop-button）
while [[ $waited -lt $max_wait ]]; do
  stop_btn_visible=$(pw_cli eval "...stop-button..." | ...)
  if [[ "$stop_btn_visible" == "false" ]]; then break; fi
  sleep 1
done

# ✅ 完成后写入 completed
python3 << 'PYEOF'
# 写入 model_call_completed 到 trace.jsonl
PYEOF
```

## 4. 文件内容嵌入

### 为什么使用 inline 方式

ChatGPT 的文件上传功能存在以下问题：
- 上传流程不稳定（+ 按钮 → 上传菜单 → 文件选择器）
- 文件解析等待时间不确定
- 上传数量限制

因此，本智能体采用 **inline 方式**，直接将文件内容嵌入提示词：

```python
# load_injection_plan_files_inline 函数
for item in plan.get("task_items", []) + plan.get("working_items", []):
    if item.get("inject_mode") == "none":
        continue
    path = item["path"]
    full_path = os.path.join(cwd, path)
    with open(full_path, "r") as file:
        content = file.read()
        # 截断过长的文件
        if len(content) > 5000:
            content = content[:2500] + "\n... [截断] ...\n" + content[-2500:]
        output_parts.append(f"【{path}】\n{content}")
```

### 嵌入后的提示词格式

```xml
<injected_files>
【TASK.md】
# TASK - 任务描述
...

【process-v0.3/convert_team_profile.py】
import pandas as pd
...
</injected_files>

<user_request>
帮我分析这个代码...
</user_request>
```

### 注意事项

- 所有 `inject_mode != "none"` 的文件都会被嵌入
- 文件超过 5000 字符会截断（保留开头和结尾）
- 不区分 `inline` 和 `full` 模式，统一嵌入内容

## 5. 完整实现示例

```bash
cmd_send() {
  local start_ts=$(get_timestamp_ms)
  export _START_TS="$start_ts"
  export _SESSION_ID="$session_id"
  export _PROMPT="$prompt"

  # 发送消息
  pw_cli fill "#prompt-textarea" "$full_prompt"
  pw_cli click "button[data-testid=\"send-button\"]"

  # 立即写入 model_call_started
  python3 << 'PYEOF'
# ... started_event ...
PYEOF

  # 等待回复完成（检测 stop-button）
  while [[ $waited -lt $max_wait ]]; do
    stop_btn_visible=$(pw_cli eval "() => {
      const stopBtn = document.querySelector('button[data-testid=\"stop-button\"]');
      return stopBtn && stopBtn.isVisible() ? 'true' : 'false';
    }" | ...)
    if [[ "$stop_btn_visible" == "false" ]]; then break; fi
    sleep 1
  done

  # 提取回复
  reply_content=$(pw_cli eval "() => {
    const assistantMsgs = document.querySelectorAll('[data-testid=\"assistant-message\"]');
    if (assistantMsgs.length > 0) {
      return assistantMsgs[assistantMsgs.length - 1].textContent.trim();
    }
    return '';
  }" | ...)

  # 写入 model_call_completed
  python3 << 'PYEOF'
# ... completed_event ...
PYEOF
}