#!/usr/bin/env bash
# Qwen Chat Runner - 外部智能体执行入口（基于 playwright-cli）
#
# 位置: external_agents/qwen-chat/runner.sh
# 用途: 通过 playwright-cli 操作千问网站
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
#
# 注意：千问的输入框是 contenteditable (Slate.js)，可以使用 fill 命令
# fill 会正确处理换行符，不会触发 Enter 发送消息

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
SESSION_NAME="qwen_session"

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
  pw_cli eval "() => window.location.href" 2>&1 | grep -o 'https://[^"]*' | head -1
}

# 千问 URL 格式: https://www.qianwen.com/chat/{conversation_id}
extract_session_id() {
  local url="$1"
  echo "${url}" | awk '{split($0, a, "/chat/"); split(a[2], b, "?"); print b[1]}'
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

# 千问输入：使用 fill 命令（contenteditable 支持 fill，且正确处理换行）
qwen_input() {
  local text="$1"

  # 使用 playwright fill 命令输入文本
  # 注意：需要用 ANSI-C quoting ($'...\n...') 传递真正的换行符
  pw_cli fill "[contenteditable=\"true\"][role=\"textbox\"]" "${text}" 2>&1 || true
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

  # Layer 6: 注入文件（如有 injection_plan）
  local injected_files=""
  if [[ -f "${INJECTION_PLAN_FILE}" ]]; then
    local files_desc=$(generate_injection_files_description)
    if [[ -n "${files_desc}" ]]; then
      injected_files="<injected_files>
${files_desc}
</injected_files>
"
    fi
  fi

  # Layer 7: 初始化消息
  local init_msg="<user_request>
Session initialized. Ready for tasks.
</user_request>"

  # 构建完整 prompt：按 Layer 顺序拼接，XML 标签自动分隔
  local init_prompt="${identity}
${history_summary}${recent_conv}${task_context}${environment}
${injected_files}${init_msg}"

  # Step 1: Attach 到 CDP
  debug_log "Attaching to CDP endpoint"
  local attach_output=$(pw_attach 2>&1)
  debug_log "Attach output: ${attach_output}"

  # Step 2: 新开标签页打开千问新聊天页面
  debug_log "Opening new tab for Qwen"
  pw_cli tab-new "https://www.qianwen.com/chat" 2>&1 || true
  sleep 3

  # Step 3: 上传文件（如有 injection_plan 中的 full 模式大文件）
  if [[ -f "${INJECTION_PLAN_FILE}" ]]; then
    upload_files_from_injection_plan
  fi

  # Step 4: 输入初始消息并发送
  debug_log "Sending init prompt"
  qwen_input "${init_prompt}"
  sleep 0.5

  # 点击发送按钮
  pw_cli click "button[aria-label=\"发送消息\"]" 2>&1 || true
  sleep 3

  # Step 5: 获取当前 URL 并提取 session_id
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
    export _TEMPLATE_ID="${AGENT_TEMPLATE_ID:-qwen-chat}"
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

# 从 injection_plan 生成文件说明（用于 send）
generate_injection_files_description() {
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

descriptions = []

def describe_item(item, category):
    path = item["path"]
    mode = item.get("inject_mode", "inline")

    if category == "working":
        desc = f"用户正在编辑的文件: {path}"
    elif category == "task":
        desc = f"任务相关文件: {path}"
    elif category == "manual":
        desc = f"手动添加的文件: {path}"
    else:
        desc = f"文件: {path}"

    if mode == "full":
        desc += "（已上传）"
    elif mode == "inline":
        desc += "（内容已嵌入上下文）"

    return desc

for item in plan.get("task_items", []):
    if item.get("inject_mode") != "none":
        descriptions.append(describe_item(item, "task"))

for item in plan.get("working_items", []):
    if item.get("inject_mode") != "none":
        descriptions.append(describe_item(item, "working"))

for item in plan.get("manual_items", []):
    descriptions.append(describe_item(item, "manual"))

if descriptions:
    print("\n".join(descriptions))
else:
    print("")
PYEOF
}

# 从 injection_plan 上传大文件（用于 init 和 send）
upload_files_from_injection_plan() {
  local upload_files=$(python3 << PYEOF
import json
import os

plan_path = os.environ.get("INJECTION_PLAN_FILE", "")
cwd = os.environ.get("CWD", "")

if not plan_path or not os.path.exists(plan_path):
    exit(0)

with open(plan_path) as f:
    plan = json.load(f)

upload_files = []

for items in [plan.get("working_items", []), plan.get("manual_items", [])]:
    for item in items:
        if item.get("inject_mode") == "full":
            path = item["path"]
            full_path = os.path.join(cwd, path) if not path.startswith("/") else path
            # 不限制大小，只要是 full 模式就上传
            try:
                if os.path.exists(full_path):
                    upload_files.append(full_path)
            except:
                pass

print(";".join(upload_files))
PYEOF
)

  if [[ -n "${upload_files}" ]]; then
    IFS=';' read -ra files <<< "${upload_files}"
    for file_path in "${files[@]}"; do
      [[ -z "${file_path}" ]] && continue
      if [[ ! -f "${file_path}" ]]; then continue; fi
      debug_log "Uploading: ${file_path}"

      # 尝试触发 file chooser，最多重试 3 次
      local retry_count=0
      local max_retry=3
      local upload_success=false

      while [[ ${retry_count} -lt ${max_retry} ]] && [[ "${upload_success}" == "false" ]]; do
        # 触发隐藏的 input[type="file"] 元素打开文件选择对话框
        pw_cli eval "() => {
          const input = document.querySelectorAll('input[type=\"file\"][name=\"file\"]')[0];
          input.click();
        }" 2>&1 || true

        # 等待 file chooser modal 打开
        sleep 1.5

        # 检查 modal state 是否为 file chooser
        local modal_state=$(pw_cli eval "() => {
          // 检查是否有 file chooser modal
          return 'checking';
        }" 2>&1 | grep -o "File chooser" || echo "")

        # 直接尝试上传，如果成功则退出循环
        local upload_result=$(pw_cli upload "${file_path}" 2>&1)
        if echo "${upload_result}" | grep -q "setFiles"; then
          debug_log "Upload successful"
          upload_success=true
        else
          debug_log "Upload attempt $((retry_count + 1)) failed, modal state not ready"
          retry_count=$((retry_count + 1))
          sleep 2
        fi
      done

      if [[ "${upload_success}" == "false" ]]; then
        debug_log "Failed to upload ${file_path} after ${max_retry} attempts"
      fi

      # 等待文件解析完成：检测发送按钮是否变为可用
      # 千问上传文件后会有"解析文件"过程，此时发送按钮 disabled
      local parse_wait=0
      local max_parse_wait=30
      while [[ ${parse_wait} -lt ${max_parse_wait} ]]; do
        local send_btn_disabled=$(pw_cli eval "() => {
          const sendBtn = document.querySelector('button[aria-label=\"发送消息\"]');
          if (!sendBtn) return 'unknown';
          return sendBtn.disabled ? 'true' : 'false';
        }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "unknown")

        if [[ "${send_btn_disabled}" == "false" ]]; then
          debug_log "File parsing complete, send button enabled"
          break
        fi

        debug_log "Waiting for file parsing... (btn_disabled=${send_btn_disabled})"
        sleep 1
        parse_wait=$((parse_wait + 1))
      done

      # 等待 modal 完全关闭
      sleep 1
    done
  fi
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
  # Layer 6: 注入文件（从 injection_plan 加载）
  local injected_files=""
  if [[ -f "${INJECTION_PLAN_FILE}" ]]; then
    local files_desc=$(generate_injection_files_description)
    if [[ -n "${files_desc}" ]]; then
      injected_files="<injected_files>
${files_desc}
</injected_files>
"
    fi
  fi

  # Layer 7: 用户请求
  local prompt=$(cat "${MSG_FILE}")
  local user_request="<user_request>
${prompt}
</user_request>"

  # Layer 7: 选中内容（如有）
  local selected=""
  if [[ -f "${SELECTED_CONTENT_FILE}" ]] && [[ -s "${SELECTED_CONTENT_FILE}" ]]; then
    selected="<selected_content>
$(cat "${SELECTED_CONTENT_FILE}")
</selected_content>"
  fi

  # 构建完整 prompt
  local full_prompt="${injected_files}${user_request}${selected}"

  # 设置环境变量供后续 Python 使用
  export _START_TS="${start_ts}"
  export _SESSION_ID="${session_id}"
  export _PROMPT="${prompt}"

  # Attach 到 CDP
  pw_attach 2>&1 || true

  # 检查当前页面是否已经是目标对话
  # 导航到目标对话（检测已有标签或新开）
  local target_url="https://www.qianwen.com/chat/${session_id}"
  navigate_to_session "${target_url}" "${session_id}"

  # ==================== 文件上传（从 injection_plan）====================
  if [[ -f "${INJECTION_PLAN_FILE}" ]]; then
    upload_files_from_injection_plan
  fi

  # ==================== 输入消息（使用 keyboard.type）====================
  debug_log "Inputting message"
  qwen_input "${full_prompt}"
  sleep 0.5

  # ==================== 点击发送按钮 ====================
  pw_cli click "button[aria-label=\"发送消息\"]" 2>&1 || true
  debug_log "Message sent"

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
        "algorithm": {"algo_type": "external_call", "algo_id": "qwen_chat"},
        "configuration": {"session_id": session_id}
    }
}

with open(trace_file, "a") as f:
    f.write(json.dumps(started_event, ensure_ascii=False) + "\n")
PYEOF

  debug_log "model_call_started written to trace.jsonl"

  # ==================== 等待回复完成 ====================
  # 千问：按钮变灰(disabled) + 内容长度稳定
  local max_wait=60
  local waited=0

  # 先等待一段时间让 AI 开始生成
  sleep 3

  # 双重条件检测：按钮变灰 + 内容稳定
  local last_len=0
  local stable_count=0
  local btn_disabled_count=0

  while [[ ${waited} -lt ${max_wait} ]]; do
    # 检测发送按钮状态
    local send_btn_disabled=$(pw_cli eval "() => {
      const sendBtn = document.querySelector('button[aria-label=\"发送消息\"]');
      if (!sendBtn) return 'false';
      return sendBtn.disabled ? 'true' : 'false';
    }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "false")

    # 检测内容长度
    local current_len=$(pw_cli eval "() => {
      const chatRound = document.querySelector('.chat-round.last-message-item');
      if (!chatRound) return '0';
      const answerWrapper = chatRound.querySelector('[class*=\"answer\"]');
      if (!answerWrapper) return '0';
      return String(answerWrapper.innerText.length);
    }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "0")

    # 按钮变灰计数
    if [[ "${send_btn_disabled}" == "true" ]]; then
      btn_disabled_count=$((btn_disabled_count + 1))
    else
      btn_disabled_count=0
    fi

    # 内容稳定计数
    if [[ "${current_len}" == "${last_len}" ]] && [[ "${current_len}" -gt 10 ]]; then
      stable_count=$((stable_count + 1))
    else
      stable_count=0
      last_len="${current_len}"
    fi

    # 双重条件满足：按钮持续变灰(>=2次) + 内容稳定(>=2次)
    if [[ ${btn_disabled_count} -ge 2 ]] && [[ ${stable_count} -ge 2 ]]; then
      debug_log "AI response complete: btn disabled (${btn_disabled_count} times), content stable (${stable_count} times, len=${current_len})"
      break
    fi

    debug_log "Waiting... btn_disabled=${send_btn_disabled} (count=${btn_disabled_count}), len=${current_len} (stable=${stable_count})"
    sleep 1
    waited=$((waited + 1))
  done

  # 等待一下确保完全渲染
  sleep 1

  # ==================== 提取回复内容 ====================
  # 千问的回复提取需要注意：
  # - 如果是代码块，innerText 会包含行号（如 "1\n{...}\n2\n...")
  # - 如果直接取 markdown 的 innerText，会包含 "json\n编辑" 等 UI 元素
  # - 需要处理三种情况：纯文本、纯代码、混合内容（文本+代码）
  local reply_content=$(pw_cli eval "() => {
    const chatRound = document.querySelector('.chat-round.last-message-item');
    if (!chatRound) return '';
    const answerWrapper = chatRound.querySelector('[class*=\"answer\"]');
    if (!answerWrapper) return '';
    const markdownEl = answerWrapper.querySelector('.qk-markdown');
    if (!markdownEl) return '';

    // 检查是否有代码块
    const codeBlocks = markdownEl.querySelectorAll('pre code');
    if (codeBlocks.length === 0) {
      // 情况1：纯文本 - 直接取 innerText，过滤常见 UI 元素
      const text = markdownEl.innerText;
      // 移除可能的 UI 元素文本（如 "编辑"、"复制" 等）
      return text.replace(/\\b编辑\\b/g, '').replace(/\\b复制\\b/g, '').trim();
    }

    // 情况2/3：有代码块 - 需要构建完整内容
    // 遍历所有子元素，保留文本和代码
    let result = '';
    const children = markdownEl.children;

    for (const child of children) {
      if (child.tagName === 'PRE') {
        // 代码块：提取代码内容，过滤行号
        const codeEl = child.querySelector('code');
        if (codeEl) {
          const codeText = codeEl.innerText;
          const lines = codeText.split('\\n');
          // 过滤纯数字行（行号）
          const cleanedLines = lines.filter(line => !/^\\d+$/.test(line.trim()));
          result += cleanedLines.join('\\n');
        }
      } else if (child.tagName === 'P' || child.tagName === 'DIV') {
        // 文本段落：直接取 innerText
        const text = child.innerText;
        if (text && !text.match(/^(编辑|复制|\\d+)$/)) {
          result += text.trim() + '\\n';
        }
      } else {
        // 其他元素：尝试取 innerText
        const text = child.innerText;
        if (text) {
          result += text.trim();
        }
      }
    }

    return result.trim();
  }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "")

  # 清理内容
  reply_content=$(echo "${reply_content}" | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')

  # ==================== 提取引用信息 ====================
  # 千问的引用在 .source-item 元素中，URL 在 data-click-extra JSON 的 ref_url 字段
  local references_content=""
  local has_ref=$(pw_cli eval "() => {
    const chatRound = document.querySelector('.chat-round.last-message-item');
    if (!chatRound) return 'no';
    const answerWrapper = chatRound.querySelector('[class*=\"answer\"]');
    if (!answerWrapper) return 'no';
    const refWrap = answerWrapper.querySelector('[class*=\"reference-wrap\"]');
    return refWrap ? 'yes' : 'no';
  }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "no")

  if [[ "${has_ref}" == "yes" ]]; then
    debug_log "Found reference button, clicking to expand"
    # 点击引用按钮展开
    pw_cli click "[class*=\"reference-wrap\"]" 2>&1 || true
    sleep 2

    # 提取引用链接（URL 在 data-click-extra 或 data-exposure-extra 的 JSON 中）
    references_content=$(pw_cli eval "() => {
      const sourceItems = document.querySelectorAll('.source-item-mqZd08, [class*=\"source-item\"]');
      const refs = [];

      for (const item of sourceItems) {
        // 从 data-click-extra 或 data-exposure-extra 解析 JSON
        const clickExtra = item.getAttribute('data-click-extra') || '';
        const exposureExtra = item.getAttribute('data-exposure-extra') || '';

        let refUrl = '';
        try {
          if (clickExtra) {
            const data = JSON.parse(clickExtra);
            refUrl = data.ref_url || '';
          }
          if (!refUrl && exposureExtra) {
            const data = JSON.parse(exposureExtra);
            refUrl = data.ref_url || '';
          }
        } catch (e) {}

        // 获取标题和来源名称
        const titleEl = item.querySelector('[class*=\"title\"]');
        const nameEl = item.querySelector('[class*=\"name\"]');
        const title = (titleEl?.innerText || '').trim().substring(0, 100);
        const name = (nameEl?.innerText || '').trim().substring(0, 50);

        if (refUrl && refUrl.startsWith('http')) {
          refs.push(title + '\\n' + name + '\\n' + refUrl);
        }
      }

      return refs.join('\\n\\n');
    }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "")

    debug_log "Extracted references: ${references_content:0:100}..."
  fi

  local end_ts=$(get_timestamp_ms)
  export _END_TS="${end_ts}"
  export _REPLY_CONTENT="${reply_content}"
  export _REFERENCES_CONTENT="${references_content}"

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
references_content = os.environ.get("_REFERENCES_CONTENT", "")
start_ts = int(os.environ.get("_START_TS", "0"))
end_ts = int(os.environ.get("_END_TS", "0"))
duration = end_ts - start_ts

# 构建 outputs 数组。data_type 必须匹配 Rust DataType 枚举。
trace_reply_content = reply_content
if references_content:
    trace_reply_content = f"{reply_content}\n\n---\n\n## 参考来源\n\n{references_content}"
outputs = [{"data_type": "text", "data_id": model_call_id, "ref_type": "context_pass", "size": len(trace_reply_content), "content": trace_reply_content}]

completed_event = {
    "event_id": str(uuid.uuid4()),
    "event_type": "model_call_completed",
    "timestamp": end_ts,
    "run_id": run_id,
    "agent_id": agent_id,
    "model_call_id": model_call_id,
    "tail": {
        "inputs": [],
        "algorithm": {"algo_type": "external_call", "algo_id": "qwen_chat"},
        "configuration": {"session_id": session_id, "has_references": bool(references_content)}
    },
    "head": {
        "outputs": outputs,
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
    "modelCallId": model_call_id,
    "hasReferences": bool(references_content)
}
if references_content:
    return_data["referencesContent"] = references_content
if reply_content:
    return_data["replyContent"] = reply_content
with open(output_dir + "/return.json", "w") as f:
    json.dump(return_data, f, ensure_ascii=False, indent=2)

print("[INFO] Task completed")
PYEOF

  unset _START_TS _END_TS _SESSION_ID _PROMPT _REPLY_CONTENT _REFERENCES_CONTENT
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
    local files_desc=$(generate_injection_files_description)
    if [[ -n "${files_desc}" ]]; then
      prompt_parts+=("<injected_files>
${files_desc}
</injected_files>")
    fi
  fi

  prompt_parts+=("</context_sync>")
  prompt_parts+=("<instruction>请根据以上信息更新你的工作上下文。</instruction>")

  local full_prompt=$(printf '%s\n' "${prompt_parts[@]}")

  local start_ts=$(get_timestamp_ms)

  pw_attach 2>&1 || true

  # 导航到目标对话（检测已有标签或新开）
  local target_url="https://www.qianwen.com/chat/${session_id}"
  navigate_to_session "${target_url}" "${session_id}"

  qwen_input "${full_prompt}"
  sleep 0.5
  pw_cli click "button[aria-label=\"发送消息\"]" 2>&1 || true

  # 等待回复完成：按钮变灰 + 内容稳定
  local max_wait=60
  local waited=0
  sleep 3

  local last_len=0
  local stable_count=0
  local btn_disabled_count=0

  while [[ ${waited} -lt ${max_wait} ]]; do
    local send_btn_disabled=$(pw_cli eval "() => {
      const sendBtn = document.querySelector('button[aria-label=\"发送消息\"]');
      if (!sendBtn) return 'false';
      return sendBtn.disabled ? 'true' : 'false';
    }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "false")

    local current_len=$(pw_cli eval "() => {
      const chatRound = document.querySelector('.chat-round.last-message-item');
      if (!chatRound) return '0';
      const answerWrapper = chatRound.querySelector('[class*=\"answer\"]');
      if (!answerWrapper) return '0';
      return String(answerWrapper.innerText.length);
    }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "0")

    if [[ "${send_btn_disabled}" == "true" ]]; then
      btn_disabled_count=$((btn_disabled_count + 1))
    else
      btn_disabled_count=0
    fi

    if [[ "${current_len}" == "${last_len}" ]] && [[ "${current_len}" -gt 10 ]]; then
      stable_count=$((stable_count + 1))
    else
      stable_count=0
      last_len="${current_len}"
    fi

    if [[ ${btn_disabled_count} -ge 2 ]] && [[ ${stable_count} -ge 2 ]]; then
      debug_log "AI response complete"
      break
    fi

    sleep 1
    waited=$((waited + 1))
  done

  sleep 1

  local reply_content=$(pw_cli eval "() => {
    const chatRound = document.querySelector('.chat-round.last-message-item');
    if (!chatRound) return '';
    const answerWrapper = chatRound.querySelector('[class*=\"answer\"]');
    if (!answerWrapper) return '';
    const contentEl = answerWrapper.querySelector('[class*=\"content\"]');
    return contentEl ? contentEl.innerText.trim() : '';
  }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "")

  reply_content=$(echo "${reply_content}" | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')

  local end_ts=$(get_timestamp_ms)
  local duration=$((end_ts - start_ts))

  export _START_TS="${start_ts}"
  export _END_TS="${end_ts}"
  export _SESSION_ID="${session_id}"
  export _PROMPT="${full_prompt}"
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
        "algorithm": {"algo_type": "external_call", "algo_id": "qwen_chat"},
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
        "algorithm": {"algo_type": "external_call", "algo_id": "qwen_chat"},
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

  local takeover_url="https://www.qianwen.com/chat/${session_id}"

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
