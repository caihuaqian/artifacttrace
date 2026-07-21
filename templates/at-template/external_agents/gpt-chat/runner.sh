#!/usr/bin/env bash
# GPT Chat Runner - 外部智能体执行入口（基于 playwright-cli）
#
# 位置: external_agents/gpt-chat/runner.sh
# 用途: 通过 playwright-cli 操作 ChatGPT 网站
#
# 使用方式:
#   source ${RUN_DIR}/env.sh && runner.sh <command>
#
# 命令:
#   init           - 初始化 session
#   send           - 发送消息
#   update-context - 更新上下文（可选）
#   takeover       - 用户接管
#   status         - 查询状态（可选）

set -e

# ==================== 环境变量（由 env.sh 提供） ====================
# RUN_ID, AGENT_ID, SESSION_ID, WORKSPACE_DIR, TASK_DIR, RUN_DIR, MSG_FILE, TIMEOUT_SECS, CDP_ENDPOINT

# 输入/输出目录（export 使 Python 可访问）
export INPUT_DIR="${RUN_DIR}/input"
export OUTPUT_DIR="${RUN_DIR}/output"
export LOG_DIR="${RUN_DIR}/log"

# 工作目录：默认 TASK_DIR
WORKING_DIR="${TASK_DIR}"

# 输出文件路径
TRACE_FILE="${RUN_DIR}/trace.jsonl"
RETURN_FILE="${OUTPUT_DIR}/return.json"
CUSTOM_ENV_VARS_FILE="${OUTPUT_DIR}/custom_env_vars.sh"

MODEL_CALL_ID="model_ext_$(date +%s)"
export MODEL_CALL_ID
TIMEOUT_SECS="${TIMEOUT_SECS:-300}"
CDP_ENDPOINT="${CDP_ENDPOINT:-http://localhost:9223}"
SESSION_NAME="gpt_session"

# ==================== 初始化输出目录 ====================

mkdir -p "${OUTPUT_DIR}"
mkdir -p "${LOG_DIR}"

# ==================== 工具函数 ====================

get_timestamp_ms() {
  if [[ "${OSTYPE}" == "darwin"* ]]; then
    perl -MTime::HiRes=time -e 'printf "%.0f\n", time * 1000'
  else
    date +%s%3N
  fi
}

generate_uuid() {
  if [[ "${OSTYPE}" == "darwin"* ]]; then
    uuidgen | tr '[:upper:]' '[:lower:]'
  else
    python3 -c "import uuid; print(str(uuid.uuid4()))"
  fi
}

# playwright-cli 命令封装
pw_cli() {
  playwright-cli -s="${SESSION_NAME}" "$@"
}

pw_attach() {
  playwright-cli -s="${SESSION_NAME}" attach --cdp="${CDP_ENDPOINT}" 2>&1 | head -20
}

get_page_url() {
  local output=$(pw_cli eval "() => window.location.href" 2>&1)
  python3 << PYEOF
import re
output = '''${output}'''
# 找 https:// 开头的 URL
match = re.search(r'https://[^\s"\']+', output)
if match:
    print(match.group(0))
PYEOF
}

# ChatGPT URL 格式: https://chatgpt.com/c/{conversation_id}
extract_session_id() {
  local url="$1"
  python3 << PYEOF
import re
url = '''${url}'''
# 提取 /c/ 后面的部分，去掉可能的查询参数
match = re.search(r'/c/([^/?]+)', url)
if match:
    print(match.group(1))
PYEOF
}

# 导航到目标对话：检测是否已有目标标签，有则切换，无则新开
navigate_to_session() {
  local target_url="$1"
  local target_session="$2"

  # 获取当前标签列表
  local tab_list=$(pw_cli tab-list 2>&1)
  debug_log "Checking tabs for target URL: ${target_url}"

  # 用 Python 解析 tab index（避免 grep/sed 的跨平台问题）
  local target_tab_index=$(python3 << PYEOF
import re
tab_list = '''${tab_list}'''
target_url = '${target_url}'

# 找包含 target_url 的行，提取 "- N:" 中的 N
for line in tab_list.split('\n'):
    if target_url in line:
        match = re.search(r'- (\d+):', line)
        if match:
            print(match.group(1))
            break
PYEOF
)

  if [[ -n "${target_tab_index}" ]] && [[ "${target_tab_index}" =~ ^[0-9]+$ ]]; then
    debug_log "Found existing tab at index ${target_tab_index}, selecting it"
    pw_cli tab-select "${target_tab_index}" 2>&1 || true
    sleep 1
    # 验证切换是否成功
    local new_url=$(get_page_url)
    if [[ "${new_url}" != *"${target_session}"* ]]; then
      debug_log "Tab select failed, falling back to new tab"
      pw_cli tab-new "${target_url}" 2>&1 || true
      sleep 2
    fi
  else
    # 目标标签不存在或解析失败，新开标签
    debug_log "Target tab not found or parse failed, opening new tab"
    pw_cli tab-new "${target_url}" 2>&1 || true
    sleep 2
  fi
}

# 写入 return.json（统一格式）
write_return_json() {
  local status="$1"
  local message="$2"
  local duration="$3"

  python3 << PYEOF
import json
import os

data = {
    "runId": os.environ.get("RUN_ID", ""),
    "sessionId": os.environ.get("SESSION_ID", ""),
    "status": "${status}",
    "message": "${message}",
    "duration_ms": ${duration}
}

if os.environ.get("_RETURN_SESSION_ID"):
    data["sessionId"] = os.environ.get("_RETURN_SESSION_ID")
if os.environ.get("_RETURN_MODEL_CALL_ID"):
    data["modelCallId"] = os.environ.get("_RETURN_MODEL_CALL_ID")
if os.environ.get("_RETURN_TAKEOVER_TYPE"):
    data["takeoverType"] = os.environ.get("_RETURN_TAKEOVER_TYPE")
if os.environ.get("_RETURN_TAKEOVER_URL"):
    data["takeoverUrl"] = os.environ.get("_RETURN_TAKEOVER_URL")
if os.environ.get("_RETURN_SESSION_STATUS"):
    data["sessionStatus"] = os.environ.get("_RETURN_SESSION_STATUS")
if os.environ.get("_RETURN_LAST_RUN_ID"):
    data["lastRunId"] = os.environ.get("_RETURN_LAST_RUN_ID")
if os.environ.get("_RETURN_CAN_TAKEOVER"):
    data["canTakeover"] = os.environ.get("_RETURN_CAN_TAKEOVER") == "true"
if os.environ.get("_RETURN_ERROR"):
    data["error"] = os.environ.get("_RETURN_ERROR")
if os.environ.get("_RETURN_REPLY_CONTENT"):
    data["replyContent"] = os.environ.get("_RETURN_REPLY_CONTENT")

output_path = os.environ.get("OUTPUT_DIR", ".") + "/return.json"
with open(output_path, "w") as f:
    json.dump(data, f, ensure_ascii=False, indent=2)
PYEOF
}

debug_log() {
  local msg="$1"
  echo "[DEBUG] ${msg}"
  if [[ -n "${LOG_DIR}" ]]; then
    echo "[DEBUG] ${msg}" >> "${LOG_DIR}/debug.log"
  fi
}

# 发送消息到 ChatGPT
send_message() {
  local message="$1"
  # 填充输入框
  pw_cli fill "#prompt-textarea" "${message}" 2>&1 || true
  sleep 0.5
  # 点击发送按钮
  pw_cli click "button[data-testid=\"send-button\"]" 2>&1 || true
}

# ==================== 辅助函数：解析 playwright-cli 输出 ====================

# 使用 Python 解析 playwright-cli eval 输出（跨平台）
parse_pw_eval_output() {
  python3 << 'PYEOF'
import sys
import re

# 读取 stdin 或从命令行获取
if len(sys.argv) > 1:
    output = sys.argv[1]
else:
    output = sys.stdin.read()

# playwright-cli 输出格式：### Result 后面是结果，### Ran 后面结束
# 或者直接输出结果（某些版本）
lines = output.strip().split('\n')

# 找到 ### Result 后的第一个非空行
result = ''
for i, line in enumerate(lines):
    if line.startswith('### Result'):
        # 找后面的内容
        for j in range(i+1, len(lines)):
            if lines[j].startswith('###'):
                break
            if lines[j].strip():
                result = lines[j].strip()
                break
        break

# 如果没找到 ### Result，尝试取第一个非空、非 ### 的行
if not result:
    for line in lines:
        if not line.startswith('###') and not line.startswith('>') and line.strip():
            result = line.strip()
            break

# 清理引号
result = result.strip('"').strip("'")
print(result)
PYEOF
}

# ==================== 命令处理 ====================

cmd_init() {
  debug_log "=== cmd_init START ==="
  debug_log "CDP_ENDPOINT=${CDP_ENDPOINT}"

  local start_ts=$(get_timestamp_ms)

  # ==================== 构建完整 init prompt（使用 XML 标签分隔）====================
  # Layer 1: 身份信息（使用拼接方式确保变量正确替换）
  local identity=$'<identity>\n你的昵称是 '
  identity+="${AGENT_ID}"
  identity+=$'（模板: '
  identity+="${AGENT_TEMPLATE_ID}"
  identity+=$'）。\n\n你正在参与多智能体框架 ArtifactTrace 的协作。\n@阿排 是内置主智能体，负责规划和协调。\n当阿排需要你的专业能力时，会通过 @'
  identity+="${AGENT_ID}"
  identity+=$' 调用你。\n\n注意：你是 Web 智能体，无法直接访问本地文件系统。\n框架会通过上传文件和提示词同步的方式传递文件给你。\n</identity>'

  # Layer 2: 历史摘要（如有）
  local history_summary=""
  if [[ -f "${HISTORY_SUMMARY_FILE}" ]]; then
    history_summary="<history_summary>
$(cat "${HISTORY_SUMMARY_FILE}")
</history_summary>
"
  fi

  # Layer 3: 最近对话（如有）
  local recent_conv=""
  if [[ -f "${RECENT_CONVERSATION_FILE}" ]]; then
    recent_conv="<recent_conversation>
$(cat "${RECENT_CONVERSATION_FILE}")
</recent_conversation>
"
  fi

  # Layer 4: 任务背景
  local task_context=""
  if [[ -f "${TASK_FILE}" ]]; then
    task_context="<task_context>
$(cat "${TASK_FILE}")
</task_context>
"
  fi
  if [[ -f "${SKILLS_FILE}" ]]; then
    task_context+="<skills>
$(cat "${SKILLS_FILE}")
</skills>
"
  fi

  # Layer 5: 工作环境
  local environment="<environment>
Workspace 根目录: ${WORKSPACE_DIR}
当前工作目录: ${CWD}
</environment>"

  # Layer 6: 注入文件（如有 injection_plan，直接嵌入文件内容）
  local injected_files=""
  if [[ -f "${INJECTION_PLAN_FILE}" ]]; then
    local files_content=$(load_injection_plan_files_inline)
    if [[ -n "${files_content}" ]]; then
      injected_files=$'\n\n<injected_files>\n'
      injected_files+="${files_content}"
      injected_files+=$'\n</injected_files>'
    fi
  fi

  # Layer 7: 初始化消息
  local init_msg=$'\n\n<user_request>\nSession initialized. Ready for tasks.\n</user_request>'

  # 构建完整 prompt：按 Layer 顺序拼接，XML 标签自动分隔
  local init_prompt="${identity}${environment}${history_summary}${recent_conv}${task_context}${injected_files}${init_msg}"

  # Step 1: Attach 到 CDP
  debug_log "Attaching to CDP endpoint"
  local attach_output=$(pw_attach 2>&1)
  debug_log "Attach output: ${attach_output}"

  # Step 2: 新开标签页打开 ChatGPT 新聊天页面
  debug_log "Opening new tab for ChatGPT"
  pw_cli tab-new "https://chatgpt.com/" 2>&1 || true
  sleep 3

  # Step 3: 发送初始化消息（文件内容已嵌入到提示词中）
  debug_log "Sending init prompt"
  send_message "${init_prompt}"
  sleep 3

  # Step 4: 获取当前 URL 并提取 session_id
  local url=$(get_page_url)
  debug_log "Current URL: ${url}"
  local session_id=$(extract_session_id "${url}")
  debug_log "Extracted session_id: ${session_id}"

  local end_ts=$(get_timestamp_ms)
  local duration=$((end_ts - start_ts))

  if [[ -n "${session_id}" ]]; then
    # 写入 custom_env_vars.sh
    echo "export SESSION_ID=\"${session_id}\"" > "${CUSTOM_ENV_VARS_FILE}"

    # 写入 session_initialized 事件到 trace.jsonl
    export _SESSION_ID="${session_id}"
    export _TEMPLATE_ID="${AGENT_TEMPLATE_ID:-gpt-chat}"
    python3 << 'PYEOF'
import json, os, uuid, time
event = {
    "event_id": str(uuid.uuid4()),
    "event_type": "session_initialized",
    "timestamp": int(time.time() * 1000),
    "run_id": os.environ.get("RUN_ID", ""),
    "agent_id": os.environ.get("AGENT_ID", ""),
    "task_id": os.environ.get("TASK_ID", ""),
    "content": json.dumps({
        "session_id": os.environ.get("_SESSION_ID", ""),
        "template_id": os.environ.get("_TEMPLATE_ID", ""),
    }),
    "tail": {
        "algorithm": {"algo_type": "external_call", "algo_id": os.environ.get("_TEMPLATE_ID", "")},
        "configuration": {"session_id": os.environ.get("_SESSION_ID", "")}
    },
    "head": None
}
trace_file = os.environ.get("RUN_DIR", "") + "/trace.jsonl"
with open(trace_file, "a") as f:
    f.write(json.dumps(event, ensure_ascii=False) + "\n")
PYEOF
    unset _SESSION_ID _TEMPLATE_ID

    # 写入 return.json
    export _RETURN_SESSION_ID="${session_id}"
    write_return_json "completed" "会话已初始化" "${duration}"
    unset _RETURN_SESSION_ID

    echo "[INFO] Session initialized: ${session_id}"
  else
    export _RETURN_ERROR="no_session_id"
    write_return_json "failed" "无法提取 SESSION_ID" "${duration}"
    unset _RETURN_ERROR
    exit 1
  fi
}

# ==================== 辅助函数 ====================

# 从 injection_plan 加载文件内容（inline 方式，嵌入到提示词）
load_injection_plan_files_inline() {
  python3 << PYEOF
import json
import os

plan_path = os.environ.get("INJECTION_PLAN_FILE", "")
cwd = os.environ.get("CWD", "")

if not plan_path or not os.path.exists(plan_path):
    print("")
    exit(0)

with open(plan_path) as f:
    plan = json.load(f)

output_parts = []

# 处理 task_items + working_items（所有 inject_mode != none 的都嵌入内容）
for item in plan.get("task_items", []) + plan.get("working_items", []):
    if item.get("inject_mode") == "none":
        continue
    path = item["path"]
    full_path = os.path.join(cwd, path) if not path.startswith("/") else path
    try:
        with open(full_path, "r") as file:
            content = file.read()
            # 截断过长的文件（超过 5000 字符）
            if len(content) > 5000:
                content = content[:2500] + "\n... [截断] ...\n" + content[-2500:]
            output_parts.append(f"【{path}】\n{content}")
    except Exception as e:
        output_parts.append(f"【{path}】\n[读取失败: {e}]")

# 处理 manual_items
for item in plan.get("manual_items", []):
    path = item["path"]
    full_path = os.path.join(cwd, path) if not path.startswith("/") else path
    try:
        with open(full_path, "r") as file:
            content = file.read()
            if len(content) > 5000:
                content = content[:2500] + "\n... [截断] ...\n" + content[-2500:]
            output_parts.append(f"【{path} - 手动添加】\n{content}")
    except Exception as e:
        output_parts.append(f"【{path} - 手动添加】\n[读取失败: {e}]")

print("\n\n".join(output_parts))
PYEOF
}

cmd_send() {
  local session_id="${SESSION_ID:-}"

  if [[ -z "${session_id}" ]]; then
    export _RETURN_ERROR="no_session"
    write_return_json "failed" "SESSION_ID 未设置" "0"
    unset _RETURN_ERROR
    exit 1
  fi

  if [[ ! -f "${MSG_FILE}" ]]; then
    export _RETURN_ERROR="no_msg_file"
    write_return_json "failed" "MSG_FILE 不存在" "0"
    unset _RETURN_ERROR
    exit 1
  fi

  local start_ts=$(get_timestamp_ms)

  # ==================== 构建 send prompt（使用 XML 标签分隔）====================
  # Layer 6: 注入文件（从 injection_plan 加载，直接嵌入文件内容）
  local injected_files=""
  if [[ -f "${INJECTION_PLAN_FILE}" ]]; then
    local files_content=$(load_injection_plan_files_inline)
    if [[ -n "${files_content}" ]]; then
      injected_files=$'<injected_files>\n'
      injected_files+="${files_content}"
      injected_files+=$'\n</injected_files>\n\n'
    fi
  fi

  # Layer 7: 用户请求
  local prompt=$(cat "${MSG_FILE}")
  local user_request=$'<user_request>\n'
  user_request+="${prompt}"
  user_request+=$'\n</user_request>'

  # Layer 7: 选中内容（如有）
  local selected=""
  if [[ -f "${SELECTED_CONTENT_FILE}" ]] && [[ -s "${SELECTED_CONTENT_FILE}" ]]; then
    selected=$'\n\n<selected_content>\n'
    selected+=$(cat "${SELECTED_CONTENT_FILE}")
    selected+=$'\n</selected_content>'
  fi

  # 构建完整 prompt（文件内容已嵌入）
  local full_prompt="${injected_files}${user_request}${selected}"

  # 设置环境变量供后续 Python 使用
  export _START_TS="${start_ts}"
  export _SESSION_ID="${session_id}"
  export _PROMPT="${prompt}"

  # Attach 到 CDP
  pw_attach 2>&1 || true

  # 导航到目标对话（检测已有标签或新开）
  local target_url="https://chatgpt.com/c/${session_id}"
  navigate_to_session "${target_url}" "${session_id}"

  # ==================== 输入消息并发送 ====================
  debug_log "Sending message"
  send_message "${full_prompt}"

  # ==================== 立即写入 model_call_started ====================
  python3 << 'PYEOF'
import json
import os
import uuid

run_id = os.environ.get("RUN_ID", "")
agent_id = os.environ.get("AGENT_ID", "")
session_id = os.environ.get("_SESSION_ID", "")
model_call_id = os.environ.get("MODEL_CALL_ID", "")
trace_file = os.environ.get("RUN_DIR", "") + "/trace.jsonl"
prompt = os.environ.get("_PROMPT", "")

started_event = {
    "event_id": str(uuid.uuid4()),
    "event_type": "model_call_started",
    "timestamp": int(os.environ.get("_START_TS", "0")),
    "run_id": run_id,
    "agent_id": agent_id,
    "model_call_id": model_call_id,
    "tail": {
        "inputs": [{"data_type": "user_input", "data_id": run_id, "ref_type": "prompt_injection", "size": len(prompt), "content": prompt}],
        "algorithm": {"algo_type": "external_call", "algo_id": "gpt_chat"},
        "configuration": {"session_id": session_id}
    }
}

with open(trace_file, "a") as f:
    f.write(json.dumps(started_event, ensure_ascii=False) + "\n")
PYEOF

  debug_log "model_call_started written to trace.jsonl"

  # ==================== 等待回复完成 ====================
  # ChatGPT: 检测 stop-button 是否可见（生成时显示，完成后消失）
  # 注意：生成图片时 stop-button 可能短暂消失，需要双重条件检测
  # 策略：stop-button 不可见 + 内容稳定
  local max_wait=120
  local waited=0

  # 先等待一段时间让 AI 开始生成
  sleep 3

  # 双重条件检测：stop-button 不可见 + 内容长度稳定
  local last_len=0
  local stable_count=0
  local stop_btn_disappeared_count=0

  while [[ ${waited} -lt ${max_wait} ]]; do
    # 检测 stop-button 是否可见
    local stop_btn_output=$(pw_cli eval "() => {
      const stopBtn = document.querySelector('button[data-testid=\"stop-button\"]');
      return stopBtn ? 'true' : 'false';
    }" 2>&1)
    local stop_btn_visible=$(echo "${stop_btn_output}" | python3 -c "
import sys
for line in sys.stdin.read().strip().split('\n'):
    if line.strip() in ('true', 'false'):
        print(line.strip())
        break
    cleaned = line.strip().strip('\"').strip(\"'\")
    if cleaned in ('true', 'false'):
        print(cleaned)
        break
else:
    print('false')
")

    # 检测内容长度（最后一条助手消息）
    local len_output=$(pw_cli eval "() => {
      const assistantMsgs = document.querySelectorAll('[data-message-author-role=\"assistant\"]');
      if (assistantMsgs.length > 0) {
        const lastMsg = assistantMsgs[assistantMsgs.length - 1];
        const markdown = lastMsg.querySelector('.markdown');
        if (markdown) {
          return String(markdown.textContent.length);
        }
        return String(lastMsg.textContent.length);
      }
      return '0';
    }" 2>&1)
    local current_len=$(echo "${len_output}" | python3 -c "
import sys
import re
for line in sys.stdin.read().strip().split('\n'):
    cleaned = line.strip().strip('\"').strip(\"'\")
    if re.match(r'^\d+$', cleaned):
        print(cleaned)
        break
else:
    print('0')
")

    # stop-button 不可见计数
    if [[ "${stop_btn_visible}" == "false" ]]; then
      stop_btn_disappeared_count=$((stop_btn_disappeared_count + 1))
    else
      stop_btn_disappeared_count=0
    fi

    # 内容稳定计数
    if [[ "${current_len}" == "${last_len}" ]] && [[ "${current_len}" -gt 10 ]]; then
      stable_count=$((stable_count + 1))
    else
      stable_count=0
      last_len="${current_len}"
    fi

    # 完成条件：stop-button 连续不可见(>=3次) + 内容稳定(>=3次)
    if [[ ${stop_btn_disappeared_count} -ge 3 ]] && [[ ${stable_count} -ge 3 ]]; then
      debug_log "AI response complete: stop-btn disappeared (${stop_btn_disappeared_count} times), content stable (${stable_count} times, len=${current_len})"
      break
    fi

    local elapsed=$((waited % 10))
    if [[ ${elapsed} -eq 0 ]]; then
      debug_log "Waiting... stop_btn=${stop_btn_visible} (disappeared_count=${stop_btn_disappeared_count}), len=${current_len} (stable=${stable_count})"
    fi

    sleep 1
    waited=$((waited + 1))
  done

  if [[ ${waited} -ge ${max_wait} ]]; then
    debug_log "Timeout reached (${max_wait} seconds)"
  fi

  # 等待一下确保完全渲染
  sleep 2

  # ==================== 提取回复内容 ====================
  local reply_output=$(pw_cli eval "() => {
    const assistantMsgs = document.querySelectorAll('[data-message-author-role=\"assistant\"]');
    if (assistantMsgs.length > 0) {
      const lastMsg = assistantMsgs[assistantMsgs.length - 1];
      const markdown = lastMsg.querySelector('.markdown');
      if (markdown) {
        return markdown.textContent;
      }
      return lastMsg.textContent;
    }
    return '';
  }" 2>&1)
  local reply_content=$(echo "${reply_output}" | python3 -c "
import sys
import json
lines = sys.stdin.read().strip().split('\n')
result_lines = []
in_result = False
for line in lines:
    if line.startswith('### Result'):
        in_result = True
        continue
    if line.startswith('### Ran'):
        break
    if line.startswith('###'):
        if in_result:
            break
        continue
    if in_result:
        result_lines.append(line)
raw_result = '\n'.join(result_lines).strip()
if raw_result:
    try:
        if raw_result.startswith('\"'):
            print(json.loads(raw_result))
        else:
            print(raw_result)
    except:
        print(raw_result)
else:
    print('')
")

  local end_ts=$(get_timestamp_ms)
  export _END_TS="${end_ts}"
  export _REPLY_CONTENT="${reply_content}"

  # ==================== 写入 model_call_completed ====================
  python3 << 'PYEOF'
import json
import os
import uuid

run_id = os.environ.get("RUN_ID", "")
agent_id = os.environ.get("AGENT_ID", "")
session_id = os.environ.get("_SESSION_ID", "")
model_call_id = os.environ.get("MODEL_CALL_ID", "")
trace_file = os.environ.get("RUN_DIR", "") + "/trace.jsonl"
output_dir = os.environ.get("OUTPUT_DIR", "")
reply_content = os.environ.get("_REPLY_CONTENT", "")
start_ts = int(os.environ.get("_START_TS", "0"))
end_ts = int(os.environ.get("_END_TS", "0"))
duration = end_ts - start_ts

completed_event = {
    "event_id": str(uuid.uuid4()),
    "event_type": "model_call_completed",
    "timestamp": end_ts,
    "run_id": run_id,
    "agent_id": agent_id,
    "model_call_id": model_call_id,
    "tail": {
        "inputs": [],
        "algorithm": {"algo_type": "external_call", "algo_id": "gpt_chat"},
        "configuration": {"session_id": session_id}
    },
    "head": {
        "outputs": [{"data_type": "text", "data_id": model_call_id, "ref_type": "context_pass", "size": len(reply_content), "content": reply_content}],
        "status": "success",
        "duration_ms": duration
    }
}

with open(trace_file, "a") as f:
    f.write(json.dumps(completed_event, ensure_ascii=False) + "\n")

return_data = {
    "runId": run_id,
    "sessionId": session_id,
    "status": "completed",
    "message": "消息已发送",
    "duration_ms": duration,
    "modelCallId": model_call_id
}
if reply_content:
    return_data["replyContent"] = reply_content[:5000]
with open(output_dir + "/return.json", "w") as f:
    json.dump(return_data, f, ensure_ascii=False, indent=2)

print("[INFO] Task completed")
PYEOF

  unset _START_TS _END_TS _SESSION_ID _PROMPT _REPLY_CONTENT
}

cmd_update_context() {
  local session_id="${SESSION_ID:-}"

  if [[ -z "${session_id}" ]]; then
    export _RETURN_ERROR="no_session"
    write_return_json "failed" "SESSION_ID 未设置" "0"
    unset _RETURN_ERROR
    exit 1
  fi

  local history_file="${HISTORY_SUMMARY_FILE:-${INPUT_DIR}/history_summary.md}"
  local recent_file="${RECENT_CONVERSATION_FILE:-${INPUT_DIR}/recent_conversation.md}"
  local task_file="${TASK_FILE:-${INPUT_DIR}/task.md}"

  local has_content=false
  [[ -f "${history_file}" ]] && has_content=true
  [[ -f "${recent_file}" ]] && has_content=true
  [[ -f "${task_file}" ]] && has_content=true

  if [[ "${has_content}" == "false" ]]; then
    export _RETURN_ERROR="no_content_files"
    write_return_json "failed" "没有任何上下文文件存在" "0"
    unset _RETURN_ERROR
    exit 1
  fi

  # ==================== 构建上下文同步提示词 ====================
  local prompt_parts=()
  prompt_parts+=("<context_sync>")

  if [[ -f "${history_file}" ]]; then
    prompt_parts+=("<history_summary>
$(cat "${history_file}")
</history_summary>")
  fi

  if [[ -f "${recent_file}" ]]; then
    prompt_parts+=("<recent_conversation>
$(cat "${recent_file}")
</recent_conversation>")
  fi

  if [[ -f "${task_file}" ]]; then
    prompt_parts+=("<task_context>
$(cat "${task_file}")
</task_context>")
  fi

  if [[ -f "${INJECTION_PLAN_FILE}" ]]; then
    local files_content=$(load_injection_plan_files_inline)
    if [[ -n "${files_content}" ]]; then
      prompt_parts+=("<injected_files>
${files_content}
</injected_files>")
    fi
  fi

  prompt_parts+=("</context_sync>")
  prompt_parts+=("<instruction>请根据以上信息更新你的工作上下文。</instruction>")

  local full_prompt=$(printf '%s\n' "${prompt_parts[@]}")

  local start_ts=$(get_timestamp_ms)

  pw_attach 2>&1 || true

  # 导航到目标对话（检测已有标签或新开）
  local target_url="https://chatgpt.com/c/${session_id}"
  navigate_to_session "${target_url}" "${session_id}"

  send_message "${full_prompt}"

  # ==================== 写入 trace.jsonl ====================
  export _START_TS="${start_ts}"
  export _SESSION_ID="${session_id}"
  export _PROMPT="${full_prompt}"

  # 等待回复完成（双重条件检测）
  local max_wait=60
  local waited=0
  sleep 3

  local last_len=0
  local stable_count=0
  local stop_btn_disappeared_count=0

  while [[ ${waited} -lt ${max_wait} ]]; do
    # 检测 stop-button 是否可见（使用 Python 解析）
    local stop_btn_visible=$(get_stop_btn_visible)

    # 检测内容长度（最后一条助手消息）
    local current_len=$(get_assistant_msg_len)

    # stop-button 不可见计数
    if [[ "${stop_btn_visible}" == "false" ]]; then
      stop_btn_disappeared_count=$((stop_btn_disappeared_count + 1))
    else
      stop_btn_disappeared_count=0
    fi

    # 内容稳定计数
    if [[ "${current_len}" == "${last_len}" ]] && [[ "${current_len}" -gt 10 ]]; then
      stable_count=$((stable_count + 1))
    else
      stable_count=0
      last_len="${current_len}"
    fi

    # 完成条件：stop-button 连续不可见(>=3次) + 内容稳定(>=3次)
    if [[ ${stop_btn_disappeared_count} -ge 3 ]] && [[ ${stable_count} -ge 3 ]]; then
      debug_log "AI response complete"
      break
    fi

    sleep 1
    waited=$((waited + 1))
  done

  sleep 1

  local reply_content=$(get_reply_content)

  local end_ts=$(get_timestamp_ms)
  local duration=$((end_ts - start_ts))

  export _END_TS="${end_ts}"
  export _REPLY_CONTENT="${reply_content}"
  export _UPDATE_TYPE="update_context"

  python3 << 'PYEOF'
import json
import os
import uuid

run_id = os.environ.get("RUN_ID", "")
agent_id = os.environ.get("AGENT_ID", "")
session_id = os.environ.get("_SESSION_ID", "")
model_call_id = os.environ.get("MODEL_CALL_ID", "")
trace_file = os.environ.get("RUN_DIR", "") + "/trace.jsonl"
output_dir = os.environ.get("OUTPUT_DIR", "")
prompt = os.environ.get("_PROMPT", "")
reply_content = os.environ.get("_REPLY_CONTENT", "")
start_ts = int(os.environ.get("_START_TS", "0"))
end_ts = int(os.environ.get("_END_TS", "0"))
duration = end_ts - start_ts

started_event = {
    "event_id": str(uuid.uuid4()),
    "event_type": "model_call_started",
    "timestamp": start_ts,
    "run_id": run_id,
    "agent_id": agent_id,
    "model_call_id": model_call_id,
    "tail": {
        "inputs": [{"data_type": "context", "data_id": run_id, "ref_type": "prompt_injection", "size": len(prompt), "content": prompt}],
        "algorithm": {"algo_type": "external_call", "algo_id": "gpt_chat"},
        "configuration": {"session_id": session_id, "update_type": "update_context"}
    }
}

completed_event = {
    "event_id": str(uuid.uuid4()),
    "event_type": "model_call_completed",
    "timestamp": end_ts,
    "run_id": run_id,
    "agent_id": agent_id,
    "model_call_id": model_call_id,
    "tail": {
        "inputs": [],
        "algorithm": {"algo_type": "external_call", "algo_id": "gpt_chat"},
        "configuration": {"session_id": session_id, "update_type": "update_context"}
    },
    "head": {
        "outputs": [{"data_type": "text", "data_id": model_call_id, "ref_type": "context_pass", "size": len(reply_content), "content": reply_content}],
        "status": "success",
        "duration_ms": duration
    }
}

with open(trace_file, "a") as f:
    f.write(json.dumps(started_event, ensure_ascii=False) + "\n")
    f.write(json.dumps(completed_event, ensure_ascii=False) + "\n")

return_data = {
    "runId": run_id,
    "sessionId": session_id,
    "status": "completed",
    "message": "上下文已同步",
    "duration_ms": duration,
    "modelCallId": model_call_id,
    "updateType": "update_context",
    "replyContent": reply_content
}
with open(output_dir + "/return.json", "w") as f:
    json.dump(return_data, f, ensure_ascii=False, indent=2)

print("[INFO] Context updated")
PYEOF

  unset _START_TS _END_TS _SESSION_ID _PROMPT _REPLY_CONTENT _UPDATE_TYPE
}

cmd_takeover() {
  local session_id="${SESSION_ID:-}"

  if [[ -z "${session_id}" ]]; then
    export _RETURN_ERROR="no_session"
    write_return_json "failed" "SESSION_ID 未设置" "0"
    unset _RETURN_ERROR
    exit 1
  fi

  local takeover_url="https://chatgpt.com/c/${session_id}"

  export _RETURN_TAKEOVER_TYPE="web"
  export _RETURN_TAKEOVER_URL="${takeover_url}"
  write_return_json "takeover_ready" "请打开浏览器，URL 已复制到剪贴板" "500"
  unset _RETURN_TAKEOVER_TYPE _RETURN_TAKEOVER_URL

  echo "[INFO] Takeover URL: ${takeover_url}"
}

cmd_status() {
  local session_id="${SESSION_ID:-}"

  local session_status="uninitialized"
  if [[ -n "${session_id}" ]]; then
    session_status="ready"
  fi

  export _RETURN_SESSION_STATUS="${session_status}"
  export _RETURN_LAST_RUN_ID="${RUN_ID}"
  export _RETURN_CAN_TAKEOVER="true"
  write_return_json "completed" "状态查询成功" "200"
  unset _RETURN_SESSION_STATUS _RETURN_LAST_RUN_ID _RETURN_CAN_TAKEOVER
}

# ==================== 主入口 ====================

case "$1" in
  init)
    cmd_init
    ;;
  send)
    cmd_send
    ;;
  update-context)
    cmd_update_context
    ;;
  takeover)
    cmd_takeover
    ;;
  status)
    cmd_status
    ;;
  *)
    echo "用法: runner.sh <init|send|update-context|takeover|status>"
    echo ""
    echo "环境变量（由 env.sh 提供）:"
    echo "  RUN_ID, AGENT_ID, SESSION_ID, WORKSPACE_DIR, TASK_DIR, RUN_DIR, MSG_FILE, TIMEOUT_SECS"
    echo "  CDP_ENDPOINT (默认 http://localhost:9223)"
    echo "  INJECTION_PLAN_FILE (上下文注入计划)"
    exit 1
    ;;
esac
