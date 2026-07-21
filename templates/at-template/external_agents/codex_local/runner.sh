#!/usr/bin/env bash
# Codex CLI Runner - 外部智能体执行入口
#
# 位置: external_agents/codex_local/runner.sh
# 用途: 执行 Codex CLI 并写入 trace.jsonl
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
# RUN_ID, AGENT_ID, SESSION_ID, WORKSPACE_DIR, TASK_DIR, RUN_DIR, MSG_FILE, TIMEOUT_SECS, WORKING_SUBDIR

# 输入/输出目录（export 使 Python 可访问）
export INPUT_DIR="${RUN_DIR}/input"
export OUTPUT_DIR="${RUN_DIR}/output"
export LOG_DIR="${RUN_DIR}/log"

# 工作目录：默认 TASK_DIR，如果设置 WORKING_SUBDIR 则用 ${TASK_DIR}/${WORKING_SUBDIR}
WORKING_DIR="${TASK_DIR}"
if [[ -n "${WORKING_SUBDIR:-}" ]]; then
  WORKING_DIR="${TASK_DIR}/${WORKING_SUBDIR}"
fi

# 输出文件路径
TRACE_FILE="${RUN_DIR}/trace.jsonl"
RETURN_FILE="${OUTPUT_DIR}/return.json"
CUSTOM_ENV_VARS_FILE="${OUTPUT_DIR}/custom_env_vars.sh"
STATUS_FILE="${OUTPUT_DIR}/status.json"

MODEL_CALL_ID="model_ext_$(date +%s)"
export MODEL_CALL_ID  # export 给 Python 使用
TIMEOUT_SECS="${TIMEOUT_SECS:-300}"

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
    if command -v uuidgen &> /dev/null; then
      uuidgen | tr '[:upper:]' '[:lower:]'
    else
      python3 -c "import uuid; print(str(uuid.uuid4()))"
    fi
  fi
}

run_with_timeout() {
  local cmd="$1"
  local timeout_secs="${TIMEOUT_SECS}"

  if command -v timeout &> /dev/null; then
    timeout "${timeout_secs}" bash -c "${cmd}"
  elif command -v gtimeout &> /dev/null; then
    gtimeout "${timeout_secs}" bash -c "${cmd}"
  else
    bash -c "${cmd}"
  fi
}

run_with_timeout_cmd() {
  local timeout_secs="${TIMEOUT_SECS}"

  if command -v timeout &> /dev/null; then
    timeout "${timeout_secs}" "$@"
  elif command -v gtimeout &> /dev/null; then
    gtimeout "${timeout_secs}" "$@"
  else
    "$@"
  fi
}

append_codex_exec_args() {
  CODEX_EXEC_ARGS=(--skip-git-repo-check)

  if [[ -n "${CODEX_MODEL:-}" ]]; then
    CODEX_EXEC_ARGS+=(-m "${CODEX_MODEL}")
  fi
  if [[ -n "${CODEX_PROFILE:-}" ]]; then
    CODEX_EXEC_ARGS+=(-p "${CODEX_PROFILE}")
  fi
  if [[ -n "${CODEX_SANDBOX:-}" ]]; then
    CODEX_EXEC_ARGS+=(-s "${CODEX_SANDBOX}")
  fi
  if [[ -n "${CODEX_APPROVAL_POLICY:-}" ]]; then
    CODEX_EXEC_ARGS+=(-a "${CODEX_APPROVAL_POLICY}")
  fi
}

append_codex_resume_args() {
  CODEX_RESUME_ARGS=(--skip-git-repo-check)

  if [[ -n "${CODEX_MODEL:-}" ]]; then
    CODEX_RESUME_ARGS+=(-m "${CODEX_MODEL}")
  fi
}

extract_codex_session_id() {
  local events_file="$1"
  local stderr_file="${2:-}"

  python3 - "${events_file}" "${stderr_file}" << 'PYEOF'
import json
import os
import re
import sys

events_file = sys.argv[1] if len(sys.argv) > 1 else ""
stderr_file = sys.argv[2] if len(sys.argv) > 2 else ""
uuid_re = re.compile(r"[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}")
preferred_keys = {"session_id", "thread_id", "conversation_id"}

def walk(value, key=""):
    if isinstance(value, dict):
        for k, v in value.items():
            yield from walk(v, str(k))
    elif isinstance(value, list):
        for item in value:
            yield from walk(item, key)
    elif isinstance(value, str):
        yield key, value

def scan_jsonl(path):
    if not path or not os.path.exists(path):
        return None
    fallback = None
    with open(path, "r", errors="replace") as f:
        for line in f:
            line = line.strip()
            if not line:
                continue
            try:
                obj = json.loads(line)
            except Exception:
                match = uuid_re.search(line)
                if match and fallback is None:
                    fallback = match.group(0)
                continue
            for key, value in walk(obj):
                key_l = key.lower()
                match = uuid_re.search(value)
                if key_l in preferred_keys and value:
                    return match.group(0) if match else value
                if match and ("session" in key_l or "thread" in key_l or "conversation" in key_l):
                    return match.group(0)
                if match and fallback is None:
                    fallback = match.group(0)
    return fallback

session_id = scan_jsonl(events_file)
if not session_id and stderr_file and os.path.exists(stderr_file):
    with open(stderr_file, "r", errors="replace") as f:
        text = f.read()
    match = uuid_re.search(text)
    if match:
        session_id = match.group(0)

if session_id:
    print(session_id)
PYEOF
}

# 写入 return.json（统一格式，用 Python 正确转义）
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

# 额外参数通过环境变量传递
if os.environ.get("_RETURN_SESSION_ID"):
    data["sessionId"] = os.environ.get("_RETURN_SESSION_ID")
if os.environ.get("_RETURN_MODEL_CALL_ID"):
    data["modelCallId"] = os.environ.get("_RETURN_MODEL_CALL_ID")
if os.environ.get("_RETURN_TAKEOVER_TYPE"):
    data["takeoverType"] = os.environ.get("_RETURN_TAKEOVER_TYPE")
if os.environ.get("_RETURN_TAKEOVER_COMMAND"):
    data["takeoverCommand"] = os.environ.get("_RETURN_TAKEOVER_COMMAND")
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

# 写入 trace.jsonl
write_trace() {
  echo "$1" >> "${TRACE_FILE}"
}

# CLI Agent：构建文件路径列表（不 inline 内容）
build_file_path_list() {
  python3 << 'PYEOF'
import json
import os

plan_path = os.environ.get("INJECTION_PLAN_FILE", "")
cwd = os.environ.get("CWD", "")

if not plan_path or not os.path.exists(plan_path):
    print("")
    exit(0)

with open(plan_path) as f:
    plan = json.load(f)

paths = []

# 处理 task_items
for item in plan.get("task_items", []):
    if item.get("inject_mode") == "none":
        continue
    paths.append(item["path"])

# 处理 working_items
for item in plan.get("working_items", []):
    if item.get("inject_mode") == "none":
        continue
    paths.append(item["path"])

# 处理 manual_items
for item in plan.get("manual_items", []):
    paths.append(item["path"])

# CLI Agent：只输出路径列表
for p in paths:
    print(f"- {p}")
PYEOF
}

# ==================== 命令处理 ====================

cmd_init() {
  local start_ts=$(get_timestamp_ms)

  cd "${WORKING_DIR}"

  # ==================== 构建完整 init prompt（XML 标签分隔）====================
  local prompt_parts=()

  # Layer 1: 身份信息
  prompt_parts+=("<identity>")
  prompt_parts+=("你的昵称是 ${AGENT_ID}（模板: ${AGENT_TEMPLATE_ID}）。")
  prompt_parts+=("")
  prompt_parts+=("你正在参与多智能体框架 ArtifactTrace 的协作。")
  prompt_parts+=("@阿排 是内置主智能体，负责规划和协调。")
  prompt_parts+=("当阿排需要你的专业能力时，会通过 @${AGENT_ID} 调用你。")
  prompt_parts+=("")
  prompt_parts+=("注意：你是 CLI 智能体，可以直接访问本地文件系统。")
  prompt_parts+=("工作目录: ${CWD}")
  prompt_parts+=("</identity>")

  # Layer 5: 工作环境
  prompt_parts+=("")
  prompt_parts+=("<environment>")
  prompt_parts+=("Workspace 根目录: ${WORKSPACE_DIR}")
  prompt_parts+=("</environment>")

  # Layer 2: 历史摘要（如有）
  if [[ -f "${HISTORY_SUMMARY_FILE}" ]]; then
    prompt_parts+=("")
    prompt_parts+=("<history_summary>")
    prompt_parts+=("$(cat "${HISTORY_SUMMARY_FILE}")")
    prompt_parts+=("</history_summary>")
  fi

  # Layer 3: 最近对话（如有）
  if [[ -f "${RECENT_CONVERSATION_FILE}" ]]; then
    prompt_parts+=("")
    prompt_parts+=("<recent_conversation>")
    prompt_parts+=("$(cat "${RECENT_CONVERSATION_FILE}")")
    prompt_parts+=("</recent_conversation>")
  fi

  # Layer 4: 任务背景
  if [[ -f "${TASK_FILE}" ]]; then
    prompt_parts+=("")
    prompt_parts+=("<task_context>")
    prompt_parts+=("$(cat "${TASK_FILE}")")
    prompt_parts+=("</task_context>")
  fi
  if [[ -f "${SKILLS_FILE}" ]]; then
    prompt_parts+=("")
    prompt_parts+=("<skills>")
    prompt_parts+=("$(cat "${SKILLS_FILE}")")
    prompt_parts+=("</skills>")
  fi

  # Layer 6: 注入文件（CLI Agent：文件路径列表）
  if [[ -f "${INJECTION_PLAN_FILE}" ]]; then
    prompt_parts+=("")
    prompt_parts+=("<injected_files>")
    prompt_parts+=("以下文件路径可供你直接读取：")
    prompt_parts+=($(build_file_path_list))
    prompt_parts+=("</injected_files>")
  fi

  # Layer 7: 初始化消息
  prompt_parts+=("")
  prompt_parts+=("<user_request>")
  prompt_parts+=("Session initialized. Ready for tasks.")
  prompt_parts+=("</user_request>")

  # 合并为完整提示词
  local init_prompt=$(printf '%s\n' "${prompt_parts[@]}")

  # 写入临时文件，避免长文本在 shell 命令中因特殊字符/多行导致解析错误
  local temp_prompt_file="${LOG_DIR}/init_prompt.txt"
  echo "${init_prompt}" > "${temp_prompt_file}"

  local session_id=""
  local events_file="${LOG_DIR}/codex_init_events.jsonl"
  local stderr_file="${LOG_DIR}/codex_init_stderr.txt"
  local last_message_file="${LOG_DIR}/codex_init_last_message.txt"
  local exit_code=0

  append_codex_exec_args
  run_with_timeout_cmd codex exec \
    --cd "${WORKING_DIR}" \
    --json \
    --output-last-message "${last_message_file}" \
    "${CODEX_EXEC_ARGS[@]}" \
    - < "${temp_prompt_file}" > "${events_file}" 2> "${stderr_file}" || exit_code=$?

  if [[ ${exit_code} -eq 0 ]]; then
    session_id=$(extract_codex_session_id "${events_file}" "${stderr_file}")
  fi

  local end_ts=$(get_timestamp_ms)
  local duration=$((end_ts - start_ts))

  if [[ ${exit_code} -eq 0 ]] && [[ -n "${session_id}" ]]; then
    # 写入 custom_env_vars.sh
    echo "export SESSION_ID=\"${session_id}\"" > "${CUSTOM_ENV_VARS_FILE}"

    # 写入 session_initialized 事件到 trace.jsonl
    export _SESSION_ID="${session_id}"
    export _TEMPLATE_ID="${AGENT_TEMPLATE_ID:-codex_local}"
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

  elif [[ ${exit_code} -eq 124 ]]; then
    export _RETURN_ERROR="timeout"
    write_return_json "failed" "初始化超时 (${TIMEOUT_SECS}s)" "${duration}"
    unset _RETURN_ERROR
    exit 1
  elif [[ ${exit_code} -eq 0 ]]; then
    export _RETURN_ERROR="no_session_id"
    write_return_json "failed" "初始化失败：无法从 Codex 输出解析 SESSION_ID" "${duration}"
    unset _RETURN_ERROR
    exit 1
  else
    export _RETURN_ERROR="exit_code_${exit_code}"
    write_return_json "failed" "初始化失败 (exit_code=${exit_code})" "${duration}"
    unset _RETURN_ERROR
    exit 1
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
  local output_file="${LOG_DIR}/codex_last_message.txt"
  local events_file="${LOG_DIR}/codex_send_events.jsonl"
  local stderr_file="${LOG_DIR}/codex_send_stderr.txt"

  # ==================== 构建 send prompt（XML 标签分隔）====================
  local prompt_parts=()

  # Layer 4: 任务上下文
  if [[ -f "${TASK_FILE}" ]]; then
    prompt_parts+=("<task_context>")
    prompt_parts+=($(head -50 "${TASK_FILE}"))
    prompt_parts+=("</task_context>")
    prompt_parts+=("")
  fi

  # Layer 6: 注入文件（CLI Agent：文件路径列表）
  if [[ -f "${INJECTION_PLAN_FILE}" ]]; then
    prompt_parts+=("<injected_files>")
    prompt_parts+=("以下文件路径可供你直接读取：")
    prompt_parts+=($(build_file_path_list))
    prompt_parts+=("</injected_files>")
    prompt_parts+=("")
  fi

  # Layer 7: 用户请求
  local prompt=$(cat "${MSG_FILE}")
  prompt_parts+=("<user_request>")
  prompt_parts+=("${prompt}")
  prompt_parts+=("</user_request>")

  # Layer 7: 选中内容（如有）
  if [[ -f "${SELECTED_CONTENT_FILE}" ]] && [[ -s "${SELECTED_CONTENT_FILE}" ]]; then
    prompt_parts+=("")
    prompt_parts+=("<selected_content>")
    prompt_parts+=("$(cat "${SELECTED_CONTENT_FILE}")")
    prompt_parts+=("</selected_content>")
  fi

  # 合并为完整提示词
  local full_prompt=$(printf '%s\n' "${prompt_parts[@]}")

  # 写入临时文件供 codex 读取
  local temp_prompt_file="${LOG_DIR}/prompt.txt"
  echo "${full_prompt}" > "${temp_prompt_file}"

  # ==================== 立即写入 model_call_started ====================
  export _START_TS="${start_ts}"
  export _SESSION_ID="${session_id}"
  export _PROMPT="${prompt}"

  python3 << 'PYEOF'
import json, os, uuid
trace_file = os.environ.get("RUN_DIR", "") + "/trace.jsonl"
run_id = os.environ.get("RUN_ID", "")
agent_id = os.environ.get("AGENT_ID", "")
session_id = os.environ.get("_SESSION_ID", "")
model_call_id = os.environ.get("MODEL_CALL_ID", "")
prompt = os.environ.get("_PROMPT", "")
start_ts = int(os.environ.get("_START_TS", "0"))

started_event = {
    "event_id": str(uuid.uuid4()),
    "event_type": "model_call_started",
    "timestamp": start_ts,
    "run_id": run_id,
    "agent_id": agent_id,
    "model_call_id": model_call_id,
    "tail": {
        "inputs": [{"data_type": "user_input", "data_id": run_id, "ref_type": "prompt_injection", "size": len(prompt), "content": prompt}],
        "algorithm": {"algo_type": "external_call", "algo_id": "codex_local"},
        "configuration": {"session_id": session_id}
    }
}
with open(trace_file, "a") as f:
    f.write(json.dumps(started_event, ensure_ascii=False) + "\n")
PYEOF

  cd "${WORKING_DIR}"
  local exit_code=0

  append_codex_resume_args

  # codex 的 JSONL 输出（stdout）通过 tee 同时写入文件和流向 PTY
  # PTY 在 Rust 端捕获 stdout → output_callback → ExternalCallOutputChunk → 前端
  # stderr 单独保存，避免污染 JSONL
  run_with_timeout_cmd codex exec resume \
    --json \
    --output-last-message "${output_file}" \
    "${CODEX_RESUME_ARGS[@]}" \
    "${session_id}" \
    - < "${temp_prompt_file}" 2> "${stderr_file}" | tee "${events_file}"

  # 管道的退出码是 tee 的，需要用 PIPESTATUS 取 codex 的退出码
  # run_with_timeout_cmd 内部是 timeout，超时返回 124
  exit_code=${PIPESTATUS[0]}

  local end_ts=$(get_timestamp_ms)
  local duration=$((end_ts - start_ts))

  # ==================== 完成后写入 model_call_completed/failed ====================
  export _END_TS="${end_ts}"
  export _EXIT_CODE="${exit_code}"
  export _OUTPUT_FILE="${output_file}"
  export _STDERR_FILE="${stderr_file}"

  python3 << 'PYEOF'
import json, os, uuid
run_id = os.environ.get("RUN_ID", "")
agent_id = os.environ.get("AGENT_ID", "")
session_id = os.environ.get("SESSION_ID", "")
model_call_id = os.environ.get("MODEL_CALL_ID", "")
trace_file = os.environ.get("RUN_DIR", "") + "/trace.jsonl"
output_dir = os.environ.get("OUTPUT_DIR", "")
start_ts = int(os.environ.get("_START_TS", "0"))
end_ts = int(os.environ.get("_END_TS", "0"))
duration = end_ts - start_ts
exit_code = int(os.environ.get("_EXIT_CODE", "0"))
output_file = os.environ.get("_OUTPUT_FILE", "")

# 读取 Codex 最终回复；JSONL/stdout 只作为日志
codex_output = ""
if os.path.exists(output_file):
    with open(output_file, "r") as f:
        codex_output = f.read()
if not codex_output:
    stderr_file = os.environ.get("_STDERR_FILE", "")
    if os.path.exists(stderr_file):
        with open(stderr_file, "r", errors="replace") as f:
            codex_output = f.read()
output_size = len(codex_output)
output_content = codex_output if codex_output else ""

if exit_code == 0:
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
            "algorithm": {"algo_type": "external_call", "algo_id": "codex_local"},
            "configuration": {"session_id": session_id}
        },
        "head": {
            "outputs": [{"data_type": "text", "data_id": model_call_id, "ref_type": "context_pass", "size": output_size, "content": output_content}],
            "status": "success",
            "duration_ms": duration
        }
    }
    with open(trace_file, "a") as f:
        f.write(json.dumps(completed_event, ensure_ascii=False) + "\n")

    msg_preview = codex_output[:100] if codex_output else ""
    return_data = {
        "runId": run_id,
        "sessionId": session_id,
        "status": "completed",
        "message": msg_preview,
        "duration_ms": duration,
        "modelCallId": model_call_id
    }
    with open(output_dir + "/return.json", "w") as f:
        json.dump(return_data, f, ensure_ascii=False, indent=2)
    print("[INFO] Task completed")

elif exit_code == 124:
    # model_call_failed (timeout)
    failed_event = {
        "event_id": str(uuid.uuid4()),
        "event_type": "model_call_failed",
        "timestamp": end_ts,
        "run_id": run_id,
        "agent_id": agent_id,
        "model_call_id": model_call_id,
        "tail": {
            "inputs": [],
            "algorithm": {"algo_type": "external_call", "algo_id": "codex_local"},
            "configuration": {"session_id": session_id}
        },
        "head": {
            "status": "failed",
            "error": "timeout",
            "duration_ms": duration
        }
    }
    with open(trace_file, "a") as f:
        f.write(json.dumps(failed_event, ensure_ascii=False) + "\n")

    return_data = {
        "runId": run_id,
        "sessionId": session_id,
        "status": "failed",
        "message": f"执行超时 ({os.environ.get('TIMEOUT_SECS', '300')}s)",
        "duration_ms": duration,
        "modelCallId": model_call_id,
        "error": "timeout"
    }
    with open(output_dir + "/return.json", "w") as f:
        json.dump(return_data, f, ensure_ascii=False, indent=2)

else:
    # model_call_failed
    failed_event = {
        "event_id": str(uuid.uuid4()),
        "event_type": "model_call_failed",
        "timestamp": end_ts,
        "run_id": run_id,
        "agent_id": agent_id,
        "model_call_id": model_call_id,
        "tail": {
            "inputs": [],
            "algorithm": {"algo_type": "external_call", "algo_id": "codex_local"},
            "configuration": {"session_id": session_id}
        },
        "head": {
            "status": "failed",
            "error": f"exit_code_{exit_code}",
            "duration_ms": duration
        }
    }
    with open(trace_file, "a") as f:
        f.write(json.dumps(failed_event, ensure_ascii=False) + "\n")

    return_data = {
        "runId": run_id,
        "sessionId": session_id,
        "status": "failed",
        "message": f"执行失败 (exit_code={exit_code})",
        "duration_ms": duration,
        "modelCallId": model_call_id,
        "error": f"exit_code_{exit_code}"
    }
    with open(output_dir + "/return.json", "w") as f:
        json.dump(return_data, f, ensure_ascii=False, indent=2)
PYEOF

  unset _START_TS _END_TS _EXIT_CODE _OUTPUT_FILE _STDERR_FILE _SESSION_ID _PROMPT

  if [[ ${exit_code} -ne 0 ]]; then
    exit 1
  fi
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

  # ==================== 构建上下文同步提示词（XML 标签分隔）====================
  local prompt_parts=()

  # Layer 2: 历史摘要
  if [[ -f "${history_file}" ]]; then
    prompt_parts+=("<history_summary>")
    prompt_parts+=("$(cat "${history_file}")")
    prompt_parts+=("</history_summary>")
    prompt_parts+=("")
  fi

  # Layer 3: 最近对话
  if [[ -f "${recent_file}" ]]; then
    prompt_parts+=("<recent_conversation>")
    prompt_parts+=("$(cat "${recent_file}")")
    prompt_parts+=("</recent_conversation>")
    prompt_parts+=("")
  fi

  # Layer 4: 任务信息
  if [[ -f "${task_file}" ]]; then
    prompt_parts+=("<task_context>")
    prompt_parts+=("$(cat "${task_file}")")
    prompt_parts+=("</task_context>")
    prompt_parts+=("")
  fi

  # Layer 6: 注入文件（CLI Agent：文件路径列表）
  if [[ -f "${INJECTION_PLAN_FILE}" ]]; then
    prompt_parts+=("<injected_files>")
    prompt_parts+=("以下文件路径可供你直接读取：")
    prompt_parts+=($(build_file_path_list))
    prompt_parts+=("</injected_files>")
    prompt_parts+=("")
  fi

  # 结束提示
  prompt_parts+=("<user_request>")
  prompt_parts+=("请根据以上信息更新你的工作上下文。")
  prompt_parts+=("</user_request>")

  # 合并为完整提示词
  local full_prompt=$(printf '%s\n' "${prompt_parts[@]}")

  # 写入临时文件，避免长文本在 shell 命令中因特殊字符/多行导致解析错误
  local temp_prompt_file="${LOG_DIR}/update_context_prompt.txt"
  echo "${full_prompt}" > "${temp_prompt_file}"

  local start_ts=$(get_timestamp_ms)

  cd "${WORKING_DIR}"

  # 导出环境变量供 Python 使用
  export _START_TS="${start_ts}"
  export _SESSION_ID="${session_id}"
  export _PROMPT="${full_prompt}"

  # 发送上下文更新到 Codex
  local output_file="${LOG_DIR}/codex_update_last_message.txt"
  local events_file="${LOG_DIR}/codex_update_events.jsonl"
  local stderr_file="${LOG_DIR}/codex_update_stderr.txt"
  local exit_code=0

  append_codex_resume_args
  run_with_timeout_cmd codex exec resume \
    --json \
    --output-last-message "${output_file}" \
    "${CODEX_RESUME_ARGS[@]}" \
    "${session_id}" \
    - < "${temp_prompt_file}" > "${events_file}" 2> "${stderr_file}" || exit_code=$?

  local end_ts=$(get_timestamp_ms)
  local duration=$((end_ts - start_ts))
  export _END_TS="${end_ts}"

  if [[ ${exit_code} -eq 0 ]]; then
    # 提取回复内容（去除一些控制字符）
    local reply_content=""
    if [[ -f "${output_file}" ]]; then
      reply_content=$(sed 's/\x1b\[[0-9;]*m//g' "${output_file}" | tr '\n' ' ')
    fi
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
        "algorithm": {"algo_type": "external_call", "algo_id": "codex_local"},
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
        "algorithm": {"algo_type": "external_call", "algo_id": "codex_local"},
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
  else
    export _RETURN_ERROR="exit_code_${exit_code}"
    write_return_json "failed" "上下文同步失败" "${duration}"
    unset _RETURN_ERROR
    exit 1
  fi
}

cmd_takeover() {
  local session_id="${SESSION_ID:-}"

  if [[ -z "${session_id}" ]]; then
    export _RETURN_ERROR="no_session"
    write_return_json "failed" "SESSION_ID 未设置" "0"
    unset _RETURN_ERROR
    exit 1
  fi

  # 生成接管命令
  local takeover_command="cd \"${WORKING_DIR}\" && codex resume --include-non-interactive \"${session_id}\""

  # 写入 return.json
  export _RETURN_TAKEOVER_TYPE="cli"
  export _RETURN_TAKEOVER_COMMAND="${takeover_command}"
  write_return_json "takeover_ready" "请打开命令行，粘贴以下命令" "500"
  unset _RETURN_TAKEOVER_TYPE _RETURN_TAKEOVER_COMMAND

  echo "[INFO] Takeover command ready: ${takeover_command}"
}

cmd_status() {
  local session_id="${SESSION_ID:-}"

  # 简单检查：如果有 SESSION_ID，就认为 ready
  local session_status="uninitialized"
  if [[ -n "${session_id}" ]]; then
    session_status="ready"
  fi

  # 写入 return.json（status 命令额外字段）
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
    echo "  RUN_ID, AGENT_ID, SESSION_ID, WORKSPACE_DIR, TASK_DIR, WORKING_SUBDIR, RUN_DIR, MSG_FILE, TIMEOUT_SECS"
    echo ""
    echo "输出文件："
    echo "  ${OUTPUT_DIR}/return.json        - 统一返回结果"
    echo "  ${OUTPUT_DIR}/custom_env_vars.sh - init 输出的持久化变量"
    echo "  ${RUN_DIR}/trace.jsonl           - send 输出的 trace 事件"
    exit 1
    ;;
esac
