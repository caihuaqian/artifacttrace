#!/usr/bin/env bash
# OPL Chat Runner - 外部智能体执行入口（基于 playwright-cli）
#
# 位置: external_agents/opl-chat/runner.sh
# 用途: 通过 playwright-cli 操作 OPL 网站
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
SESSION_NAME="opl_session"
DEFAULT_MODEL="${DEFAULT_MODEL:-}"

# ==================== 初始化输出目录 ====================

mkdir -p "${OUTPUT_DIR}"
mkdir -p "${LOG_DIR}"

# 记录当前命令（供退出诊断使用）
RUNNER_CMD="${1:-}"

# 退出时记录返回码，便于在 run 目录排查失败原因
runner_exit_trap() {
  local rc=$?
  if [[ -n "${LOG_DIR}" ]] && [[ -f "${LOG_DIR}/debug.log" ]]; then
    echo "[DEBUG][$(date '+%H:%M:%S')] ==== runner.sh EXIT rc=${rc} (cmd=${RUNNER_CMD}) ====" >> "${LOG_DIR}/debug.log"
  fi
}
trap runner_exit_trap EXIT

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

# playwright-cli 命令封装（带日志：记录每次调用的返回码与输出）
pw_cli() {
  debug_log "[pw_cli] call: playwright-cli -s=\"${SESSION_NAME}\" $*"
  local out rc=0
  out=$(playwright-cli -s="${SESSION_NAME}" "$@" 2>&1) || rc=$?
  # 截断过长输出，避免日志爆炸
  debug_log "[pw_cli] rc=${rc} | out: ${out:0:800}"
  printf '%s' "${out}"
  return "${rc}"
}

pw_attach() {
  debug_log "[pw_attach] call: playwright-cli -s=\"${SESSION_NAME}\" attach --cdp=${CDP_ENDPOINT}"
  local out rc=0
  out=$(playwright-cli -s="${SESSION_NAME}" attach --cdp="${CDP_ENDPOINT}" 2>&1 | head -20) || rc=$?
  debug_log "[pw_attach] rc=${rc} | out: ${out:0:800}"
  printf '%s\n' "${out}"
}

get_page_url() {
  pw_cli eval "() => window.location.href" 2>&1 | grep -o 'https://[^"]*' | head -1
}

# OPL URL 格式: https://lds.opl.chat/c/{conversation_id}
extract_session_id() {
  local url="$1"
  echo "${url}" | awk '{split($0, a, "/c/"); split(a[2], b, "?"); print b[1]}'
}

# 轮询等待页面 URL 变为 /c/{conversation_id}
# 发送首条消息后 OPL/Open WebUI 会异步创建对话并改写 URL，固定 sleep 容易读早。
# 返回最终读到的 url（成功时 rc=0，超时 rc=1）。
wait_for_session_url() {
  local max_wait="${1:-30}"
  local poll_interval="${2:-1}"
  local waited=0
  local url=""
  debug_log "Waiting for session URL (max ${max_wait}s, interval ${poll_interval}s)..."
  while [[ ${waited} -lt ${max_wait} ]]; do
    url=$(get_page_url)
    if [[ "${url}" == */c/* ]]; then
      debug_log "Session URL appeared after ${waited}s: ${url}"
      echo "${url}"
      return 0
    fi
    debug_log "Waiting... (${waited}s) url=${url:-<empty>}"
    sleep "${poll_interval}"
    waited=$((waited + poll_interval))
  done
  debug_log "Session URL did NOT appear within ${max_wait}s (last url: ${url:-<empty>})"
  echo "${url}"
  return 1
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
  local ts
  ts=$(date '+%H:%M:%S')
  local line="[DEBUG][${ts}] ${msg}"
  echo "${line}"
  if [[ -n "${LOG_DIR}" ]]; then
    echo "${line}" >> "${LOG_DIR}/debug.log"
  fi
}

# 启动时把环境与关键依赖的可用性写入 run 目录，方便排查（如 playwright-cli 缺失）
dump_env_diagnostics() {
  debug_log "==== ENV DIAGNOSTICS (cmd=${RUNNER_CMD:-<none>}) ===="
  debug_log "RUN_ID=${RUN_ID} | AGENT_ID=${AGENT_ID} | AGENT_TYPE=${AGENT_TYPE} | TEMPLATE=${AGENT_TEMPLATE_ID}"
  debug_log "RUN_DIR=${RUN_DIR}"
  debug_log "TASK_DIR=${TASK_DIR} | WORKSPACE_DIR=${WORKSPACE_DIR} | CWD=${CWD}"
  debug_log "CDP_ENDPOINT=${CDP_ENDPOINT} | SESSION_NAME=${SESSION_NAME} | TIMEOUT_SECS=${TIMEOUT_SECS}"
  debug_log "PATH=${PATH}"
  debug_log "NODE_PATH=${NODE_PATH:-<unset>}"

  if command -v playwright-cli >/dev/null 2>&1; then
    debug_log "playwright-cli: FOUND -> $(command -v playwright-cli)"
  else
    debug_log "playwright-cli: !!! NOT FOUND in PATH !!!"
  fi

  if command -v node >/dev/null 2>&1; then
    debug_log "node: $(command -v node) ($(node -v 2>/dev/null))"
  else
    debug_log "node: NOT FOUND"
  fi

  if command -v npx >/dev/null 2>&1; then
    debug_log "npx: $(command -v npx)"
  else
    debug_log "npx: NOT FOUND"
  fi

  if [[ -n "${WORKSPACE_DIR}" ]]; then
    local np="${WORKSPACE_DIR}/node_playwright"
    if [[ -d "${np}" ]]; then
      debug_log "node_playwright: EXISTS (${np})"
      [[ -f "${np}/dependentlib/playwright/playwright/cli.js" ]] && debug_log "  - playwright/cli.js (bin=playwright) present"
      [[ -f "${np}/dependentlib/playwright/@playwright/cli.js" ]] && debug_log "  - @playwright/cli.js (mcp) present"
    else
      debug_log "node_playwright: MISSING (${np})"
    fi
  fi
  debug_log "==== END ENV DIAGNOSTICS ===="
}

# 发送消息到 OPL（点击发送按钮）
send_message() {
  local message="$1"
  # 填充输入框
  pw_cli fill "#chat-input" "${message}" 2>&1 || true
  sleep 0.5
  # 点击发送按钮（黑色背景的 submit 按钮）
  pw_cli eval "() => {
    const chatInput = document.querySelector('#chat-input');
    let container = chatInput;
    for (let i = 0; i < 5 && container; i++) {
      container = container.parentElement;
    }
    const submitBtn = container ? Array.from(container.querySelectorAll('button')).find(b =>
      b.type === 'submit' && b.className.includes('bg-black')
    ) : null;
    if (submitBtn) submitBtn.click();
  }" 2>&1 || true
}

# ==================== 命令处理 ====================

cmd_init() {
  debug_log "=== cmd_init START ==="
  debug_log "CDP_ENDPOINT=${CDP_ENDPOINT}"

  local start_ts=$(get_timestamp_ms)

  # ==================== 构建完整 init prompt（使用 XML 标签分隔）====================
  # Layer 1: 身份信息
  local identity=$'<identity>\n你的昵称是 '
  identity+="${AGENT_ID}"
  identity+=$'（模板: '
  identity+="${AGENT_TEMPLATE_ID}"
  identity+=$'）。\n\n你正在参与多智能体框架 ArtifactTrace 的协作。\n@阿排 是内置主智能体，负责规划和协调。\n当阿排需要你的专业能力时，会通过 @'
  identity+="${AGENT_ID}"
  identity+=$' 调用你。\n\n注意：你是 Web 智能体，无法直接访问本地文件系统。\n框架会通过上传文件和提示词同步的方式传递文件给你。\n</identity>'

  # Layer 5: 工作环境
  local environment=$'\n\n<environment>\nWorkspace 根目录: '
  environment+="${WORKSPACE_DIR}"
  environment+=$'\n当前工作目录: '
  environment+="${CWD}"
  environment+=$'\n</environment>'

  # Layer 2: 历史摘要（如有）
  local history_summary=""
  if [[ -f "${HISTORY_SUMMARY_FILE}" ]]; then
    history_summary=$'\n\n<history_summary>\n'
    history_summary+=$(cat "${HISTORY_SUMMARY_FILE}")
    history_summary+=$'\n</history_summary>'
  fi

  # Layer 3: 最近对话（如有）
  local recent_conv=""
  if [[ -f "${RECENT_CONVERSATION_FILE}" ]]; then
    recent_conv=$'\n\n<recent_conversation>\n'
    recent_conv+=$(cat "${RECENT_CONVERSATION_FILE}")
    recent_conv+=$'\n</recent_conversation>'
  fi

  # Layer 4: 任务背景
  local task_context=""
  if [[ -f "${TASK_FILE}" ]]; then
    task_context=$'\n\n<task_context>\n'
    task_context+=$(cat "${TASK_FILE}")
    task_context+=$'\n</task_context>'
  fi
  if [[ -f "${SKILLS_FILE}" ]]; then
    task_context+=$'\n\n<skills>\n'
    task_context+=$(cat "${SKILLS_FILE}")
    task_context+=$'\n</skills>'
  fi

  # Layer 6: 注入文件（如有）
  local injected_files=""
  if [[ -f "${INJECTION_PLAN_FILE}" ]]; then
    injected_files=$'\n\n<injected_files>\n'
    injected_files+=$(load_injection_plan_files_inline)
    injected_files+=$'\n</injected_files>'
  fi

  # Layer 7: 初始化消息
  local init_msg=$'\n\n<user_request>\nSession initialized. Ready for tasks.\n</user_request>'

  # 构建完整 prompt：按 Layer 顺序拼接，XML 标签自动分隔
  local init_prompt="${identity}${environment}${history_summary}${recent_conv}${task_context}${injected_files}${init_msg}"

  # Step 1: Attach 到 CDP
  debug_log "Attaching to CDP endpoint"
  local attach_output=$(pw_attach 2>&1)
  debug_log "Attach output: ${attach_output}"

  # Step 2: 新开一个标签页，然后导航到 OPL 网站
  debug_log "Opening new tab for OPL"
  pw_cli tab-new "https://lds.opl.chat/" 2>&1 || true
  sleep 3

  # Step 2.5: 选择默认模型（使用搜索框筛选）
  # 方法：点击选择模型按钮 -> 在搜索框输入模型名 -> 点击第一个匹配项
  local default_model="${DEFAULT_MODEL:-gpt-5.5}"
  debug_log "Attempting to select model: ${default_model}"

  # 点击模型选择按钮
  pw_cli click "button[aria-label=\"选择模型\"]" 2>&1 || true
  sleep 2

  # 在搜索框输入模型名进行筛选
  pw_cli fill "input[placeholder=\"搜索模型\"]" "${default_model}" 2>&1 || true
  sleep 1

  # 点击第一个匹配的选项
  pw_cli eval "() => {
    const options = document.querySelectorAll('[role=\"option\"]');
    const target = Array.from(options).find(opt => (opt.innerText || '').includes('${default_model}'));
    if (target) target.click();
  }" 2>&1 || true
  sleep 1
  debug_log "Model selected: ${default_model}"

  # Step 3: 点击新对话（仅在已有对话时需要）
  local current_url=$(get_page_url)
  local current_session=$(extract_session_id "${current_url}")
  if [[ -n "${current_session}" ]]; then
    debug_log "Creating new chat (current URL has session)"
    pw_cli click "button[aria-label=\"新对话\"]" 2>&1 || pw_cli click "text=新对话" 2>&1 || true
    sleep 2
  else
    debug_log "Already at new conversation state (root URL)"
  fi

  # Step 4: 上传文件（如有 injection_plan 中的大文件）
  if [[ -f "${INJECTION_PLAN_FILE}" ]]; then
    upload_files_from_injection_plan
  fi

  # Step 5: 发送初始化消息
  debug_log "Sending init prompt"
  send_message "${init_prompt}"

  # Step 6: 轮询等待 URL 变为 /c/{conversation_id}，再提取 session_id
  # （首条消息后 OPL 异步创建对话，URL 有延迟，固定 sleep 会读早）
  local url
  url=$(wait_for_session_url 30 1)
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
    export _TEMPLATE_ID="${AGENT_TEMPLATE_ID:-opl-chat}"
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

# 从 injection_plan 加载文件内容（inline 方式）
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

for item in plan.get("task_items", []) + plan.get("working_items", []):
    if item.get("inject_mode") == "none":
        continue
    path = item["path"]
    full_path = os.path.join(cwd, path) if not path.startswith("/") else path
    try:
        with open(full_path, "r") as file:
            content = file.read()
            if len(content) > 5000:
                content = content[:2500] + "\n... [截断] ...\n" + content[-2500:]
            output_parts.append(f"【{path}】\n{content}")
    except:
        pass

for item in plan.get("manual_items", []):
    path = item["path"]
    full_path = os.path.join(cwd, path) if not path.startswith("/") else path
    try:
        with open(full_path, "r") as file:
            content = file.read()
            if len(content) > 5000:
                content = content[:2500] + "\n... [截断] ...\n" + content[-2500:]
            output_parts.append(f"【{path} - 手动添加】\n{content}")
    except:
        pass

print("\n\n".join(output_parts))
PYEOF
}

# 从 injection_plan 上传大文件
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
      pw_cli eval "() => { document.querySelector('#input-menu-button')?.click(); }" 2>&1 || true
      sleep 0.5
      pw_cli eval "() => {
        const btns = Array.from(document.querySelectorAll('button')).filter(b => b.textContent?.includes('上传文件'));
        if (btns.length > 0) btns[0].click();
      }" 2>&1 || true
      sleep 0.3
      pw_cli upload "${file_path}" 2>&1 || true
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
  # 注意：send 不带 task_context，只在 update-context 时带

  # Layer 6: 注入文件（从 injection_plan 加载）
  local injected_files=""
  if [[ -f "${INJECTION_PLAN_FILE}" ]]; then
    injected_files=$'<injected_files>\n'
    injected_files+=$(load_injection_plan_files_inline)
    injected_files+=$'\n</injected_files>\n\n'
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

  # 构建完整 prompt：按 Layer 顺序拼接，XML 标签自动分隔
  local full_prompt="${injected_files}${user_request}${selected}"

  # Attach 到 CDP
  pw_attach 2>&1 || true

  # 检查当前页面是否已经是目标对话
  # 导航到目标对话（检测已有标签或新开）
  local target_url="https://lds.opl.chat/c/${session_id}"
  navigate_to_session "${target_url}" "${session_id}"

  # ==================== 文件上传（从 injection_plan 中的大文件）====================
  if [[ -f "${INJECTION_PLAN_FILE}" ]]; then
    upload_files_from_injection_plan
  fi

  # 输入消息并发送
  send_message "${full_prompt}"

  # ==================== 等待回复完成 ====================
  # Open WebUI: 检测发送按钮状态 + 内容长度稳定
  # AI 回复时发送按钮会变灰(disabled)，回复完成后恢复
  local max_wait=60
  local waited=0

  # 先等待一段时间让 AI 开始生成
  sleep 2

  # 双重条件检测：发送按钮可用 + 内容稳定
  local last_len=0
  local stable_count=0
  local btn_enabled_count=0

  while [[ ${waited} -lt ${max_wait} ]]; do
    # 检测停止按钮是否消失（Open WebUI 生成时显示"停止"按钮）
    local btn_enabled=$(pw_cli eval "() => {
      const chatInput = document.querySelector('#chat-input');
      let container = chatInput;
      for (let i = 0; i < 5 && container; i++) { container = container.parentElement; }
      // 检查是否有停止按钮（包含 'stop' 或 '停止' 文字/aria-label）
      const stopBtn = container ? Array.from(container.querySelectorAll('button')).find(b =>
        b.innerText.includes('停止') || b.getAttribute('aria-label')?.includes('stop') || b.className.includes('stop')
      ) : null;
      // 停止按钮不存在表示完成
      return stopBtn ? 'false' : 'true';
    }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "false")

    # 检测 assistant 内容长度
    local current_len=$(pw_cli eval "() => {
      // Open WebUI 的回复内容在 [class*=\"prose\"] 元素中
      const proseEls = document.querySelectorAll('[class*=\"prose\"]');
      if (proseEls.length > 0) {
        // 找最后一个有内容的 prose 元素
        for (let i = proseEls.length - 1; i >= 0; i--) {
          const len = proseEls[i].innerText.trim().length;
          if (len > 10) {
            return String(len);
          }
        }
      }
      return '0';
    }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "0")

    # 发送按钮恢复可用计数
    if [[ "${btn_enabled}" == "true" ]]; then
      btn_enabled_count=$((btn_enabled_count + 1))
    else
      btn_enabled_count=0
    fi

    # 内容稳定计数
    if [[ "${current_len}" == "${last_len}" ]] && [[ "${current_len}" -gt 10 ]]; then
      stable_count=$((stable_count + 1))
    else
      stable_count=0
      last_len="${current_len}"
    fi

    # 双重条件满足：发送按钮可用(>=2次) + 内容稳定(>=2次)
    if [[ ${btn_enabled_count} -ge 2 ]] && [[ ${stable_count} -ge 2 ]]; then
      debug_log "AI response complete: btn enabled (${btn_enabled_count} times), content stable (${stable_count} times, len=${current_len})"
      break
    fi

    debug_log "Waiting... btn_enabled=${btn_enabled} (count=${btn_enabled_count}), len=${current_len} (stable=${stable_count})"
    sleep 1
    waited=$((waited + 1))
  done

  # 等待一下确保完全渲染
  sleep 1

  # 提取回复内容（Open WebUI 的回复在 prose 元素中）
  local reply_content=$(pw_cli eval "() => {
    // Open WebUI 的 AI 回复在 [class*=\"prose\"] 元素中
    const proseEls = document.querySelectorAll('[class*=\"prose\"]');
    if (proseEls.length > 0) {
      // 找最后一个有内容的 prose 元素
      for (let i = proseEls.length - 1; i >= 0; i--) {
        const text = proseEls[i].innerText.trim();
        if (text.length > 10) {
          return text;
        }
      }
    }
    return '';
  }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "")

  # 清理回复内容
  reply_content=$(echo "${reply_content}" | sed 's/^[[:space:]]*//;s/[[:space:]]*$//' | tr '\n' ' ')

  local end_ts=$(get_timestamp_ms)
  local duration=$((end_ts - start_ts))

  # 导出环境变量供 Python 使用
  export _START_TS="${start_ts}"
  export _END_TS="${end_ts}"
  export _SESSION_ID="${session_id}"
  export _PROMPT="${prompt}"
  export _REPLY_CONTENT="${reply_content}"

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
start_ts = int(os.environ.get("_START_TS", "0"))
end_ts = int(os.environ.get("_END_TS", "0"))
duration = end_ts - start_ts

event_id = str(uuid.uuid4())
event_id_end = str(uuid.uuid4())

# model_call_started
started_event = {
    "event_id": event_id,
    "event_type": "model_call_started",
    "timestamp": start_ts,
    "run_id": run_id,
    "agent_id": agent_id,
    "model_call_id": model_call_id,
    "tail": {
        "inputs": [{"data_type": "user_input", "data_id": run_id, "ref_type": "prompt_injection", "size": len(prompt), "content": prompt}],
        "algorithm": {"algo_type": "external_call", "algo_id": "opl_chat"},
        "configuration": {"session_id": session_id}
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
        "algorithm": {"algo_type": "external_call", "algo_id": "opl_chat"},
        "configuration": {"session_id": session_id}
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
    "message": "消息已发送",
    "duration_ms": duration,
    "modelCallId": model_call_id,
    "replyContent": reply_content
}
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

  # 构建拼接提示词：按 Layer 2→3→4→6 顺序
  local prompt_parts=()
  prompt_parts+=("【上下文同步】")

  # Layer 2: 历史摘要
  if [[ -f "${history_file}" ]]; then
    prompt_parts+=("")
    prompt_parts+=("## 历史摘要")
    prompt_parts+=($(cat "${history_file}"))
  fi

  # Layer 3: 最近对话
  if [[ -f "${recent_file}" ]]; then
    prompt_parts+=("")
    prompt_parts+=("## 最近对话")
    prompt_parts+=($(cat "${recent_file}"))
  fi

  # Layer 4: 任务信息
  if [[ -f "${task_file}" ]]; then
    prompt_parts+=("")
    prompt_parts+=("## 任务信息")
    prompt_parts+=($(cat "${task_file}"))
  fi

  # Layer 6: 注入文件（如有）
  if [[ -f "${INJECTION_PLAN_FILE}" ]]; then
    prompt_parts+=("")
    prompt_parts+=("## 相关文件")
    prompt_parts+=($(load_injection_plan_files_inline))
  fi

  # 结束提示
  prompt_parts+=("")
  prompt_parts+=("请根据以上信息更新你的工作上下文。")

  # 合并为完整提示词
  local full_prompt=$(printf '%s\n' "${prompt_parts[@]}")

  local start_ts=$(get_timestamp_ms)

  # Attach 到 CDP
  pw_attach 2>&1 || true

  # 检查当前页面是否已经是目标对话
  # 导航到目标对话（检测已有标签或新开）
  local target_url="https://lds.opl.chat/c/${session_id}"
  navigate_to_session "${target_url}" "${session_id}"

  # 输入消息并发送
  send_message "${full_prompt}"

  # 等待回复完成：发送按钮可用 + 内容稳定
  local max_wait=60
  local waited=0
  sleep 2

  local last_len=0
  local stable_count=0
  local btn_enabled_count=0

  while [[ ${waited} -lt ${max_wait} ]]; do
    local btn_enabled=$(pw_cli eval "() => {
      const chatInput = document.querySelector('#chat-input');
      let container = chatInput;
      for (let i = 0; i < 5 && container; i++) { container = container.parentElement; }
      // 检查是否有停止按钮（包含 'stop' 或 '停止' 文字/aria-label）
      const stopBtn = container ? Array.from(container.querySelectorAll('button')).find(b =>
        b.innerText.includes('停止') || b.getAttribute('aria-label')?.includes('stop') || b.className.includes('stop')
      ) : null;
      // 停止按钮不存在表示完成
      return stopBtn ? 'false' : 'true';
    }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "false")

    local current_len=$(pw_cli eval "() => {
      // Open WebUI 的回复内容在 [class*=\"prose\"] 元素中
      const proseEls = document.querySelectorAll('[class*=\"prose\"]');
      if (proseEls.length > 0) {
        // 找最后一个有内容的 prose 元素
        for (let i = proseEls.length - 1; i >= 0; i--) {
          const len = proseEls[i].innerText.trim().length;
          if (len > 10) {
            return String(len);
          }
        }
      }
      return '0';
    }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "0")

    if [[ "${btn_enabled}" == "true" ]]; then
      btn_enabled_count=$((btn_enabled_count + 1))
    else
      btn_enabled_count=0
    fi

    if [[ "${current_len}" == "${last_len}" ]] && [[ "${current_len}" -gt 10 ]]; then
      stable_count=$((stable_count + 1))
    else
      stable_count=0
      last_len="${current_len}"
    fi

    if [[ ${btn_enabled_count} -ge 2 ]] && [[ ${stable_count} -ge 2 ]]; then
      debug_log "AI response complete"
      break
    fi

    sleep 1
    waited=$((waited + 1))
  done

  sleep 1

  # 提取回复内容
  local reply_content=$(pw_cli eval "() => {
    const assistantEls = document.querySelectorAll('[class*=\"assistant\"], .response');
    if (assistantEls.length > 0) {
      return assistantEls[assistantEls.length - 1].innerText;
    }
    const allMessages = document.querySelectorAll('.user-message, .message');
    for (let i = allMessages.length - 1; i >= 0; i--) {
      if (!allMessages[i].className.includes('user')) {
        return allMessages[i].innerText;
      }
    }
    return '';
  }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;${d}' | tr -d '"' || echo "")

  reply_content=$(echo "${reply_content}" | sed 's/^[[:space:]]*//;s/[[:space:]]*$//' | tr '\n' ' ')

  local end_ts=$(get_timestamp_ms)
  local duration=$((end_ts - start_ts))

  # 导出环境变量供 Python 使用
  export _START_TS="${start_ts}"
  export _END_TS="${end_ts}"
  export _SESSION_ID="${session_id}"
  export _PROMPT="${full_prompt}"
  export _REPLY_CONTENT="${reply_content}"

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
start_ts = int(os.environ.get("_START_TS", "0"))
end_ts = int(os.environ.get("_END_TS", "0"))
duration = end_ts - start_ts

event_id = str(uuid.uuid4())
event_id_end = str(uuid.uuid4())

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
        "algorithm": {"algo_type": "external_call", "algo_id": "opl_chat"},
        "configuration": {"session_id": session_id, "update_type": "update_context"}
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
        "algorithm": {"algo_type": "external_call", "algo_id": "opl_chat"},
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

  unset _START_TS _END_TS _SESSION_ID _PROMPT _REPLY_CONTENT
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
  local takeover_url="https://lds.opl.chat/c/${session_id}"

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

# 记录环境与依赖可用性到 run 目录（在执行任何命令前）
dump_env_diagnostics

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
    echo "  CDP_ENDPOINT (默认 http://localhost:9222)"
    echo "  INJECTION_PLAN_FILE (上下文注入计划)"
    exit 1
    ;;
esac
