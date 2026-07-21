#!/usr/bin/env bash
# Kimi Chat Runner - 外部智能体执行入口（基于 playwright-cli）
#
# 位置: external_agents/kimi-chat/runner.sh
# 用途: 通过 playwright-cli 操作 Kimi 网站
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
CDP_ENDPOINT="${CDP_ENDPOINT:-http://localhost:9222}"
SESSION_NAME="kimi_session"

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
  identity+=$'）。\n\n你正在参与一个多智能体框架（ArtifactTrace）的协作任务。\n在这个框架中：\n- @阿排 是内置的主智能体，负责任务规划、工具调用和结果汇总\n- 当阿排需要你的专业能力时，会通过 @'
  identity+="${AGENT_ID}"
  identity+=$' 调用你\n- 你的回复会被阿排整合到整体任务流程中。\n\n注意：你是 Web 智能体，无法直接访问本地文件系统。\n框架会通过上传文件和提示词同步的方式传递文件给你。\n</identity>'

  # Layer 2: 历史摘要（如有）
  local history_summary=""
  if [[ -f "${HISTORY_SUMMARY_FILE}" ]]; then
    history_summary="<history_summary>\n$(cat "${HISTORY_SUMMARY_FILE}")\n</history_summary>\n"
  fi

  # Layer 3: 最近对话（如有）
  local recent_conv=""
  if [[ -f "${RECENT_CONVERSATION_FILE}" ]]; then
    recent_conv="<recent_conversation>\n$(cat "${RECENT_CONVERSATION_FILE}")\n</recent_conversation>\n"
  fi

  # Layer 4: 任务背景
  local task_context=""
  if [[ -f "${TASK_FILE}" ]]; then
    task_context="<task_context>\n$(cat "${TASK_FILE}")\n</task_context>\n"
  fi
  if [[ -f "${SKILLS_FILE}" ]]; then
    task_context+="<skills>\n$(cat "${SKILLS_FILE}")\n</skills>\n"
  fi

  # Layer 5: 工作环境
  local environment="<environment>
当前工作目录: ${CWD}
Workspace 根目录: ${WORKSPACE_DIR}
</environment>"

  # Layer 6: 注入文件（如有 injection_plan）
  local injected_files=""
  if [[ -f "${INJECTION_PLAN_FILE}" ]]; then
    local files_desc=$(generate_injection_files_description)
    if [[ -n "${files_desc}" ]]; then
      injected_files="<injected_files>\n${files_desc}\n</injected_files>\n"
    fi
  fi

  # Layer 7: 初始化消息
  local init_msg="<message>\nSession initialized. Ready for tasks.\n</message>"

  # 构建完整 prompt：按 Layer 顺序拼接，XML 标签自动分隔
  local init_prompt="${identity}\n${history_summary}${recent_conv}${task_context}${environment}\n${injected_files}${init_msg}"

  # Step 1: Attach 到 CDP
  debug_log "Attaching to CDP endpoint"
  local attach_output=$(pw_attach 2>&1)
  debug_log "Attach output: ${attach_output}"

  # Step 2: 新开标签页打开 Kimi 新聊天页面
  debug_log "Opening new tab for Kimi"
  pw_cli tab-new "https://www.kimi.com/?chat_enter_method=new_chat" 2>&1 || true
  sleep 3

  # Step 3: 上传文件（如有 injection_plan 中的 full 模式大文件）
  if [[ -f "${INJECTION_PLAN_FILE}" ]]; then
    upload_files_from_injection_plan
  fi

  # Step 4: 输入初始消息并发送
  debug_log "Sending init prompt"
  pw_cli fill "getByRole('textbox')" "${init_prompt}" --submit 2>&1 || true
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
    export _TEMPLATE_ID="${AGENT_TEMPLATE_ID:-kimi-chat}"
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

    # 根据类别生成说明
    if category == "working":
        desc = f"用户正在编辑的文件: {path}"
    elif category == "task":
        desc = f"任务相关文件: {path}"
    elif category == "manual":
        desc = f"手动添加的文件: {path}"
    else:
        desc = f"文件: {path}"

    # 添加模式说明
    if mode == "full":
        desc += "（已上传）"
    elif mode == "inline":
        desc += "（内容已嵌入上下文）"

    return desc

# 处理 task_items
for item in plan.get("task_items", []):
    if item.get("inject_mode") != "none":
        descriptions.append(describe_item(item, "task"))

# 处理 working_items
for item in plan.get("working_items", []):
    if item.get("inject_mode") != "none":
        descriptions.append(describe_item(item, "working"))

# 处理 manual_items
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
  python3 << PYEOF
import json
import os

plan_path = os.environ.get("INJECTION_PLAN_FILE", "")
cwd = os.environ.get("CWD", "")

if not plan_path or not os.path.exists(plan_path):
    exit(0)

with open(plan_path) as f:
    plan = json.load(f)

upload_files = []

# 收集 full 模式的大文件（> 10KB）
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

# 输出文件列表（分号分隔）
print(";".join(upload_files))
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
  # Layer 6: 注入文件（从 injection_plan 加载，只生成描述）
  local injected_files=""
  if [[ -f "${INJECTION_PLAN_FILE}" ]]; then
    local files_desc=$(generate_injection_files_description)
    if [[ -n "${files_desc}" ]]; then
      injected_files="<injected_files>\n${files_desc}\n</injected_files>\n"
    fi
  fi

  # Layer 7: 用户请求
  local prompt=$(cat "${MSG_FILE}")
  local user_request="<user_request>\n${prompt}\n</user_request>\n"

  # Layer 7: 选中内容（如有）
  local selected=""
  if [[ -f "${SELECTED_CONTENT_FILE}" ]] && [[ -s "${SELECTED_CONTENT_FILE}" ]]; then
    selected="<selected_content>\n$(cat "${SELECTED_CONTENT_FILE}")\n</selected_content>\n"
  fi

  # 构建完整 prompt：按 Layer 顺序拼接，XML 标签自动分隔
  local full_prompt="${injected_files}${user_request}${selected}"

  # 设置环境变量供后续 Python 使用
  export _START_TS=$(get_timestamp_ms)
  export _SESSION_ID="${session_id}"
  export _PROMPT="${prompt}"

  # Attach 到 CDP
  pw_attach 2>&1 || true

  # 导航到目标对话（检测已有标签或新开）
  local target_url="https://www.kimi.com/chat/${session_id}"
  navigate_to_session "${target_url}" "${session_id}"

  # ==================== 文件上传（从 injection_plan）====================
  if [[ -f "${INJECTION_PLAN_FILE}" ]]; then
    local upload_files=$(upload_files_from_injection_plan)
    if [[ -n "${upload_files}" ]]; then
      debug_log "Uploading files from injection_plan: ${upload_files}"
      IFS=';' read -ra upload_files_arr <<< "${upload_files}"
      for file_path in "${upload_files_arr[@]}"; do
        [[ -z "${file_path}" ]] && continue
        if [[ ! -f "${file_path}" ]]; then
          debug_log "Warning: File not found: ${file_path}"
          continue
        fi
        debug_log "Uploading file: ${file_path}"
        # 点击加号按钮
        pw_cli eval "() => {
          const btn = document.querySelector('.toolkit-trigger-btn') || document.querySelector('.add-icon-button');
          if (btn) { btn.click(); return 'clicked'; }
          return 'not found';
        }" 2>&1 || true
        sleep 0.5
        # 点击"文件和图片"
        pw_cli eval "() => {
          const divs = Array.from(document.querySelectorAll('div'));
          const fileDiv = divs.find(d => {
            const text = d.textContent?.trim();
            return text === '文件和图片' || (text?.includes('文件') && text?.includes('图片') && text.length < 20);
          });
          if (fileDiv) { fileDiv.click(); return 'clicked'; }
          return 'not found';
        }" 2>&1 || true
        sleep 0.3
        pw_cli upload "${file_path}" 2>&1 || true
        debug_log "File uploaded: ${file_path}"
        sleep 2  # 等待文件处理
      done

      # 等待所有文件上传完成（检测文件名出现在消息区域）
      debug_log "Waiting for files to be processed..."
      local upload_wait=0
      local max_upload_wait=30
      while [[ ${upload_wait} -lt ${max_upload_wait} ]]; do
        # 检测是否有上传进度条或加载状态
        local has_uploading=$(pw_cli eval "() => {
          const bodyText = document.body.innerText;
          // 检测上传相关的状态文本
          if (bodyText.includes('上传中') || bodyText.includes('上传失败') || bodyText.includes('正在处理')) {
            return '1';
          }
          return '0';
        }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "0")

        if [[ "${has_uploading}" == "0" ]]; then
          debug_log "Files processed"
          break
        fi

        sleep 1
        upload_wait=$((upload_wait + 1))
      done

      # 额外等待确保文件完全加载
      sleep 2
      debug_log "All files uploaded and processed"
    fi
  fi

  # ==================== 输入消息 ====================
  # 注意：先 fill，等发送按钮可用后再 click
  pw_cli fill "getByRole('textbox')" "${full_prompt}" 2>&1 || true

  # ==================== 等待发送按钮可用 ====================
  # 文件上传后需要等待解析完成，发送按钮才会变成可用
  debug_log "Waiting for send button to be enabled..."
  local max_send_wait=30
  local send_waited=0

  while [[ ${send_waited} -lt ${max_send_wait} ]]; do
    local send_btn_ready=$(pw_cli eval "() => {
      const sendContainer = document.querySelector('.send-button-container');
      if (!sendContainer) return 'not_found';
      const style = window.getComputedStyle(sendContainer);
      const cursor = style.cursor;
      const opacity = style.opacity;
      // 发送按钮可用时 cursor='pointer', opacity='1'
      if (cursor === 'pointer' && opacity === '1') return 'ready';
      return 'waiting';
    }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "not_found")

    if [[ "${send_btn_ready}" == "ready" ]]; then
      debug_log "Send button is ready"
      break
    fi

    debug_log "Send button status: ${send_btn_ready}, waiting..."
    sleep 1
    send_waited=$((send_waited + 1))
  done

  # ==================== 点击发送按钮 ====================
  pw_cli click ".send-button-container" 2>&1 || true
  debug_log "Message sent"

  # ==================== 立即写入 model_call_started ====================
  local start_ts=$(get_timestamp_ms)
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

event_id = str(uuid.uuid4())
started_event = {
    "event_id": event_id,
    "event_type": "model_call_started",
    "timestamp": int(os.environ.get("_START_TS", "0")),
    "run_id": run_id,
    "agent_id": agent_id,
    "model_call_id": model_call_id,
    "tail": {
        "inputs": [{"data_type": "user_input", "data_id": run_id, "ref_type": "prompt_injection", "size": len(prompt), "content": prompt}],
        "algorithm": {"algo_type": "external_call", "algo_id": "kimi_chat"},
        "configuration": {"session_id": session_id}
    }
}

with open(trace_file, "a") as f:
    f.write(json.dumps(started_event, ensure_ascii=False) + "\n")
PYEOF

  debug_log "model_call_started written to trace.jsonl"

  # ==================== 等待回复完成 ====================
  # 策略：检测段数增加 + 新段内容稳定
  # 完成条件：assistant-actions 出现 + 内容稳定 3 秒
  # 超时保护：总等待时间不超过 180 秒
  local max_total_wait=180  # 总超时时间（秒）
  local total_waited=0

  # 记录发送前的 segment 数量
  local initial_count=$(pw_cli eval "() => {
    const segments = document.querySelectorAll('.segment-content');
    return String(segments.length);
  }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "0")
  debug_log "Initial segment count: ${initial_count}"

  # 阶段1：等待新 segment 出现或完成标志出现（最长等待 15 秒）
  # 优化：如果完成标志已出现，直接跳过此阶段
  local segment_wait=0
  local max_segment_wait=15

  while [[ ${segment_wait} -lt ${max_segment_wait} ]] && [[ ${total_waited} -lt ${max_total_wait} ]]; do
    pw_cli eval "() => { window.scrollTo(0, document.body.scrollHeight); }" 2>&1 || true

    local current_count=$(pw_cli eval "() => {
      const segments = document.querySelectorAll('.segment-content');
      return String(segments.length);
    }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "0")

    # 同时检测完成标志（快速跳过）
    local early_flag=$(pw_cli eval "() => {
      const segments = document.querySelectorAll('.segment-content');
      const lastSegment = segments.length > 0 ? segments[segments.length - 1] : null;
      if (!lastSegment) return '0';
      if (lastSegment.querySelector('.segment-assistant-actions')) return '1';
      if (lastSegment.querySelectorAll('.icon-button').length > 0) return '1';
      return '0';
    }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "0")

    # 如果 segment 数量增加 或 完成标志已出现，跳过等待
    if [[ "${current_count}" -gt "${initial_count}" ]]; then
      debug_log "New segment appeared: ${current_count}"
      break
    fi
    if [[ "${early_flag}" == "1" ]]; then
      debug_log "Completion flag already present, skipping segment wait"
      break
    fi

    sleep 1
    segment_wait=$((segment_wait + 1))
    total_waited=$((total_waited + 1))
  done

  # 阶段2：等待内容稳定（完成条件：完成标志出现 + 内容稳定 3 秒）
  local last_len=0
  local stable_count=0

  while [[ ${total_waited} -lt ${max_total_wait} ]]; do
    # 滚动到最后 segment
    pw_cli eval "() => {
      const segments = document.querySelectorAll('.segment-content');
      const lastSegment = segments.length > 0 ? segments[segments.length - 1] : null;
      if (lastSegment) lastSegment.scrollIntoView({ behavior: 'instant', block: 'end' });
    }" 2>&1 || true

    # 检测回复完成标志（多种方式）
    # 1. segment-assistant-actions（有引用时出现）
    # 2. icon-button（复制、编辑等按钮，回复完成后出现）
    # 3. 内容稳定检测（兜底）
    local has_completion_flag=$(pw_cli eval "() => {
      const segments = document.querySelectorAll('.segment-content');
      const lastSegment = segments.length > 0 ? segments[segments.length - 1] : null;
      if (!lastSegment) return '0';

      // 方式1: 检测 segment-assistant-actions
      if (lastSegment.querySelector('.segment-assistant-actions')) return '1';

      // 方式2: 检测 icon-button（回复完成后的操作按钮）
      const iconButtons = lastSegment.querySelectorAll('.icon-button');
      if (iconButtons.length > 0) return '1';

      // 方式3: 检测其他完成标志（如 markdown-container 已渲染完整）
      const markdownContainer = lastSegment.querySelector(':scope > .segment-content-box > .markdown-container');
      if (markdownContainer && markdownContainer.children.length > 0) {
        // 检测是否有"复制"等按钮在 markdown 附近
        const parentBox = markdownContainer.parentElement;
        if (parentBox && parentBox.querySelectorAll('.icon-button, button').length > 0) return '1';
      }

      return '0';
    }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "0")

    # 检测内容长度
    local current_len=$(pw_cli eval "() => {
      const segments = document.querySelectorAll('.segment-content');
      const lastSegment = segments.length > 0 ? segments[segments.length - 1] : null;
      if (!lastSegment) return '0';
      const contentBox = lastSegment.querySelector('.segment-content-box');
      if (!contentBox) return '0';
      return String(contentBox.innerText.length);
    }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "0")

    # 内容稳定计数：长度不变
    # 逻辑：有完成标志时，只要内容稳定即可（不要求长度）
    #       无完成标志时，需要内容足够长（>50）才计数
    if [[ "${current_len}" == "${last_len}" ]] && [[ "${current_len}" -gt 0 ]]; then
      if [[ "${has_completion_flag}" == "1" ]]; then
        # 有完成标志，只要内容稳定就计数（不限长度）
        stable_count=$((stable_count + 1))
        debug_log "Stable with completion flag: len=${current_len}, stable_count=${stable_count}"
      elif [[ "${current_len}" -gt 50 ]]; then
        # 无完成标志，但内容足够长且稳定，计数（兜底）
        stable_count=$((stable_count + 1))
        debug_log "Stable (long content fallback): len=${current_len}, stable_count=${stable_count}"
      else
        stable_count=0
        debug_log "Stable but short and no flag: len=${current_len}, flag=${has_completion_flag}"
      fi
    else
      stable_count=0
      last_len="${current_len}"
      debug_log "Changed: len=${current_len}, flag=${has_completion_flag}"
    fi

    # 完成条件：连续稳定检测（有完成标志或长内容兜底）
    if [[ ${stable_count} -ge 3 ]]; then
      debug_log "Reply completed: stable for ${stable_count} checks (len=${current_len}, flag=${has_completion_flag})"
      break
    fi

    sleep 0.5
    total_waited=$((total_waited + 1))
  done

  if [[ ${total_waited} -ge ${max_total_wait} ]]; then
    debug_log "Timeout reached (${max_total_wait} seconds)"
  fi

  # 等待一下确保完全渲染
  sleep 1

  # ==================== 滚动到最后一条回复 ====================
  # Kimi 的 innerText 可能只返回视口内可见部分，需要先滚动到底部
  pw_cli eval "() => {
    const segments = document.querySelectorAll('.segment-content');
    const lastSegment = segments.length > 0 ? segments[segments.length - 1] : null;
    if (lastSegment) {
      lastSegment.scrollIntoView({ behavior: 'instant', block: 'end' });
    }
  }" 2>&1 || true
  sleep 0.5

  # ==================== 提取回复内容（使用 DOM 结构）====================
  # 注意：
  # 1. 正常回复：contentBox 有 .markdown-container（直接子元素）
  # 2. 特殊提示（如"聊太长了"）：没有 .markdown-container，内容直接在 contentBox
  local reply_content=$(pw_cli eval "() => {
    const segments = document.querySelectorAll('.segment-content');
    const lastSegment = segments.length > 0 ? segments[segments.length - 1] : null;
    if (!lastSegment) return '';
    const contentBox = lastSegment.querySelector('.segment-content-box');
    if (!contentBox) return '';

    // 优先从 markdown-container 获取
    const markdownContainer = contentBox.querySelector(':scope > .markdown-container');
    if (markdownContainer) {
      return markdownContainer.innerText.trim();
    }

    // 如果没有 markdown-container，直接从 contentBox 获取（特殊情况）
    const text = contentBox.innerText.trim();
    return text;
  }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "")

  # ==================== 提取引用信息 ====================
  # 检测是否有"引用"按钮，如果有则点击并提取引用链接
  local references_content=""
  local has_ref=$(pw_cli eval "() => {
    const refAction = document.querySelector('.ref-action');
    return refAction ? 'yes' : 'no';
  }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "no")

  if [[ "${has_ref}" == "yes" ]]; then
    debug_log "Found reference button, clicking to extract references"
    # 点击引用按钮展开
    pw_cli click ".ref-action" 2>&1 || true
    sleep 2

    # 提取引用链接
    references_content=$(pw_cli eval "() => {
      const refPanel = document.querySelector('.ref');
      if (!refPanel) return '';
      const links = refPanel.querySelectorAll('a[href]');
      const refs = [];
      for (const link of links) {
        const href = link.href;
        const title = (link.innerText || link.title || '').trim();
        if (href && href.startsWith('http') && !href.includes('kimi.com')) {
          // 清理标题中的换行和多余空白
          const cleanTitle = title.split('\\n')[0].trim().substring(0, 100);
          refs.push(cleanTitle + '\\n' + href);
        }
      }
      return refs.join('\\n\\n');
    }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "")

    debug_log "Extracted references: ${references_content:0:100}..."
  fi

  # 检测特殊状态（如 context 满）
  local special_status=""
  if [[ "${reply_content}" =~ "聊太长" ]] || [[ "${reply_content}" =~ "新会话" ]]; then
    special_status="context_full"
    debug_log "Detected context full: ${reply_content}"
  fi

  # 提取思维链内容（如果有 .container-block）
  local thinking_content=$(pw_cli eval "() => {
    const segments = document.querySelectorAll('.segment-content');
    const lastSegment = segments.length > 0 ? segments[segments.length - 1] : null;
    if (!lastSegment) return '';
    const containerBlock = lastSegment.querySelector('.container-block');
    if (!containerBlock) return '';
    const text = containerBlock.innerText;
    const lines = text.split('\\n').filter(l =>
      l.length > 20 &&
      !l.includes('编辑') &&
      !l.includes('复制') &&
      !l.includes('问点难的')
    );
    return lines.join('\\n').substring(0, 500);
  }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "")

  # 清理内容
  thinking_content=$(echo "${thinking_content}" | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')
  reply_content=$(echo "${reply_content}" | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')
  references_content=$(echo "${references_content}" | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')

  local end_ts=$(get_timestamp_ms)
  export _END_TS="${end_ts}"
  export _REPLY_CONTENT="${reply_content}"
  export _THINKING_CONTENT="${thinking_content}"
  export _REFERENCES_CONTENT="${references_content}"
  export _SPECIAL_STATUS="${special_status}"

  # ==================== 更新 Session 状态（contextfull）====================
  if [[ "${special_status}" == "context_full" ]]; then
    debug_log "Updating session status to contextfull"
    # 用 awk 更新 yaml 状态（跨平台稳定）
    if [[ -n "${SESSION_YAML_FILE}" ]] && [[ -f "${SESSION_YAML_FILE}" ]]; then
      awk '/^status:/ {print "status: contextfull"; next} {print}' "${SESSION_YAML_FILE}" > "${SESSION_YAML_FILE}.tmp" && mv "${SESSION_YAML_FILE}.tmp" "${SESSION_YAML_FILE}"
      debug_log "Session yaml updated: ${SESSION_YAML_FILE}"
    fi
  fi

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
thinking_content = os.environ.get("_THINKING_CONTENT", "")
references_content = os.environ.get("_REFERENCES_CONTENT", "")
special_status = os.environ.get("_SPECIAL_STATUS", "")
start_ts = int(os.environ.get("_START_TS", "0"))
end_ts = int(os.environ.get("_END_TS", "0"))
duration = end_ts - start_ts

# 构建 outputs 数组。data_type 必须匹配 Rust DataType 枚举。
outputs = []
trace_reply_content = reply_content
if references_content:
    trace_reply_content = f"{reply_content}\n\n---\n\n## 参考来源\n\n{references_content}"
outputs.append({
    "data_type": "text",
    "data_id": model_call_id,
    "ref_type": "context_pass",
    "size": len(trace_reply_content),
    "content": trace_reply_content
})

# 状态判断
status = "success"
if special_status == "context_full":
    status = "failed"

# model_call_completed
completed_event = {
    "event_id": str(uuid.uuid4()),
    "event_type": "model_call_completed",
    "timestamp": end_ts,
    "run_id": run_id,
    "agent_id": agent_id,
    "model_call_id": model_call_id,
    "tail": {
        "inputs": [],
        "algorithm": {"algo_type": "external_call", "algo_id": "kimi_chat"},
        "configuration": {"session_id": session_id, "has_thinking": bool(thinking_content), "has_references": bool(references_content), "special_status": special_status}
    },
    "head": {
        "outputs": outputs,
        "status": status,
        "duration_ms": duration
    }
}
if special_status == "context_full":
    completed_event["head"]["error"] = "context_full"

with open(trace_file, "a") as f:
    f.write(json.dumps(completed_event, ensure_ascii=False) + "\n")

# 构建 return.json
return_status = "completed"
return_message = "消息已发送"
if special_status == "context_full":
    return_status = "failed"
    return_message = "会话上下文已满，请创建新会话"

return_data = {
    "runId": run_id,
    "sessionId": session_id,
    "status": return_status,
    "message": return_message,
    "duration_ms": duration,
    "modelCallId": model_call_id,
    "hasThinking": bool(thinking_content),
    "hasReferences": bool(references_content),
    "specialStatus": special_status
}
if thinking_content:
    return_data["thinkingContent"] = thinking_content
if references_content:
    return_data["referencesContent"] = references_content
if reply_content:
    return_data["replyContent"] = reply_content
with open(output_dir + "/return.json", "w") as f:
    json.dump(return_data, f, ensure_ascii=False, indent=2)

if special_status == "context_full":
    print("[WARN] Context full detected")
else:
    print("[INFO] Task completed")
PYEOF

  unset _START_TS _END_TS _SESSION_ID _PROMPT _REPLY_CONTENT _THINKING_CONTENT _REFERENCES_CONTENT _SPECIAL_STATUS
}

cmd_update_context() {
  local session_id="${SESSION_ID:-}"

  if [[ -z "${session_id}" ]]; then
    export _RETURN_ERROR="no_session"
    write_return_json "failed" "SESSION_ID 未设置" "0"
    unset _RETURN_ERROR
    exit 1
  fi

  # 定义默认文件路径
  local history_file="${HISTORY_SUMMARY_FILE:-${INPUT_DIR}/history_summary.md}"
  local recent_file="${RECENT_CONVERSATION_FILE:-${INPUT_DIR}/recent_conversation.md}"
  local task_file="${TASK_FILE:-${INPUT_DIR}/task.md}"

  # 检查是否有至少一个文件存在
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

  # ==================== 构建上下文同步提示词（使用 XML 标签分隔）====================
  local prompt_parts=()
  prompt_parts+=("<context_sync>")

  # Layer 2: 历史摘要
  if [[ -f "${history_file}" ]]; then
    prompt_parts+=("<history_summary>\n$(cat "${history_file}")\n</history_summary>")
  fi

  # Layer 3: 最近对话
  if [[ -f "${recent_file}" ]]; then
    prompt_parts+=("<recent_conversation>\n$(cat "${recent_file}")\n</recent_conversation>")
  fi

  # Layer 4: 任务信息
  if [[ -f "${task_file}" ]]; then
    prompt_parts+=("<task_context>\n$(cat "${task_file}")\n</task_context>")
  fi

  # Layer 6: 注入文件（如有，只生成描述）
  if [[ -f "${INJECTION_PLAN_FILE}" ]]; then
    local files_desc=$(generate_injection_files_description)
    if [[ -n "${files_desc}" ]]; then
      prompt_parts+=("<injected_files>\n${files_desc}\n</injected_files>")
    fi
  fi

  prompt_parts+=("</context_sync>")
  prompt_parts+=("<instruction>\n请根据以上信息更新你的工作上下文。\n</instruction>")

  # 合并为完整提示词
  local full_prompt=$(printf '%s\n' "${prompt_parts[@]}")

  local start_ts=$(get_timestamp_ms)

  # Attach 到 CDP
  pw_attach 2>&1 || true

  # 导航到目标对话（检测已有标签或新开）
  local target_url="https://www.kimi.com/chat/${session_id}"
  navigate_to_session "${target_url}" "${session_id}"

  # 输入消息并发送
  pw_cli fill "getByRole('textbox')" "${full_prompt}" --submit 2>&1 || true

  # 等待回复开始
  sleep 3

  # 等待回复完成：检测"思考已完成"数量变化或内容稳定
  # 等待回复完成：检测 .segment-assistant-actions 和 .icon-button 出现
  local max_wait=60
  local waited=0

  while [[ ${waited} -lt ${max_wait} ]]; do
    local has_actions=$(pw_cli eval "() => {
      const segments = document.querySelectorAll('.segment-content');
      const lastSegment = segments.length > 0 ? segments[segments.length - 1] : null;
      if (!lastSegment) return '0';
      const iconButtons = lastSegment.querySelectorAll('.icon-button');
      return iconButtons.length > 0 ? String(iconButtons.length) : '0';
    }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "0")

    if [[ "${has_actions}" -gt 0 ]]; then
      debug_log "Reply completed: icon-button count = ${has_actions}"
      break
    fi

    sleep 1
    waited=$((waited + 1))
  done

  sleep 1

  # 滚动到最后一条回复
  pw_cli eval "() => {
    const segments = document.querySelectorAll('.segment-content');
    const lastSegment = segments.length > 0 ? segments[segments.length - 1] : null;
    if (lastSegment) {
      lastSegment.scrollIntoView({ behavior: 'instant', block: 'end' });
    }
  }" 2>&1 || true
  sleep 0.5

  # 提取思维链内容（先尝试展开最后一条回复的思维链折叠）
  pw_cli click ".expand-btn >> nth=0" 2>&1 || true
  sleep 1

  # 提取思维链（如果有）
  local thinking_content=$(pw_cli eval "() => {
    const allText = document.body.innerText;
    const parts = allText.split('思考已完成');
    if (parts.length >= 2) {
      const lastPart = parts[parts.length - 1];
      const lines = lastPart.trim().split('\\n');
      const thinkingLines = lines.filter(l => l.length > 30 && !l.includes('编辑') && !l.includes('复制'));
      return thinkingLines.join('\\n');
    }
    return '';
  }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "")

  # 提取最终回复内容
  local reply_content=$(pw_cli eval "() => {
    const allText = document.body.innerText;
    const parts = allText.split('思考已完成');
    if (parts.length >= 2) {
      const lastPart = parts[parts.length - 1];
      const lines = lastPart.trim().split('\\n');
      const replyLines = lines.filter(l =>
        l.length > 0 && l.length < 100 &&
        !l.includes('编辑') && !l.includes('复制') && !l.includes('分享') &&
        !l.includes('问点难的') && !l.includes('K2.6') &&
        !l.startsWith('用户') && !l.startsWith('虽然')
      );
      if (replyLines.length > 0) return replyLines[0];
    }
    const textLines = allText.split('\\n').filter(l => l.length > 5 && !l.includes('编辑'));
    return textLines[textLines.length - 1] || '';
  }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "")

  # 清理内容
  thinking_content=$(echo "${thinking_content}" | sed 's/^[[:space:]]*//;s/[[:space:]]*$//' | tr '\n' ' ')
  reply_content=$(echo "${reply_content}" | sed 's/^[[:space:]]*//;s/[[:space:]]*$//' | tr '\n' ' ')

  local end_ts=$(get_timestamp_ms)
  local duration=$((end_ts - start_ts))

  # 导出环境变量供 Python 使用
  export _START_TS="${start_ts}"
  export _END_TS="${end_ts}"
  export _SESSION_ID="${session_id}"
  export _PROMPT="${full_prompt}"
  export _REPLY_CONTENT="${reply_content}"
  export _THINKING_CONTENT="${thinking_content}"
  export _UPDATE_TYPE="update_context"

  # 用 Python 生成 trace 和 return.json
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
thinking_content = os.environ.get("_THINKING_CONTENT", "")
start_ts = int(os.environ.get("_START_TS", "0"))
end_ts = int(os.environ.get("_END_TS", "0"))
duration = end_ts - start_ts

event_id = str(uuid.uuid4())
event_id_end = str(uuid.uuid4())

# 构建 outputs 数组。data_type 必须匹配 Rust DataType 枚举。
outputs = []
outputs.append({
    "data_type": "text",
    "data_id": model_call_id,
    "ref_type": "context_pass",
    "size": len(reply_content),
    "content": reply_content
})

# model_call_started
started_event = {
    "event_id": event_id,
    "event_type": "model_call_started",
    "timestamp": start_ts,
    "run_id": run_id,
    "agent_id": agent_id,
    "model_call_id": model_call_id,
    "tail": {
        "inputs": [{"data_type": "context", "data_id": run_id, "ref_type": "prompt_injection", "size": len(prompt), "content": prompt}],
        "algorithm": {"algo_type": "external_call", "algo_id": "kimi_chat"},
        "configuration": {"session_id": session_id, "has_thinking": bool(thinking_content), "update_type": "update_context"}
    }
}

# model_call_completed
completed_event = {
    "event_id": event_id_end,
    "event_type": "model_call_completed",
    "timestamp": end_ts,
    "run_id": run_id,
    "agent_id": agent_id,
    "model_call_id": model_call_id,
    "tail": {
        "inputs": [],
        "algorithm": {"algo_type": "external_call", "algo_id": "kimi_chat"},
        "configuration": {"session_id": session_id, "has_thinking": bool(thinking_content), "update_type": "update_context"}
    },
    "head": {
        "outputs": outputs,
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
    "hasThinking": bool(thinking_content)
}
if thinking_content:
    return_data["thinkingContent"] = thinking_content
if reply_content:
    return_data["replyContent"] = reply_content
with open(output_dir + "/return.json", "w") as f:
    json.dump(return_data, f, ensure_ascii=False, indent=2)

print("[INFO] Context updated")
PYEOF

  unset _START_TS _END_TS _SESSION_ID _PROMPT _REPLY_CONTENT _THINKING_CONTENT _UPDATE_TYPE
}

cmd_takeover() {
  local session_id="${SESSION_ID:-}"

  if [[ -z "${session_id}" ]]; then
    export _RETURN_ERROR="no_session"
    write_return_json "failed" "SESSION_ID 未设置" "0"
    unset _RETURN_ERROR
    exit 1
  fi

  # Web 类型：生成 URL
  local takeover_url="https://www.kimi.com/chat/${session_id}"

  # 写入 return.json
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
    echo "  UPLOAD_FILES (可选，待上传文件列表，分号分隔)"
    exit 1
    ;;
esac
