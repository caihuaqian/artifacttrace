# CLI 类型外部智能体导入指南

本文档说明如何导入 CLI 类型的外部智能体（通过命令行工具执行）。

## 1. 前置条件

### 1.1 命令行工具

CLI 类型智能体通过本地命令行工具执行，需要确保工具已安装：

```bash
# 检查目标工具是否可用
which claude-code  # Claude Code CLI
which cursor-cli   # Cursor CLI
which aider        # Aider CLI
```

### 1.2 Python 环境

用于 JSON 转义处理（避免 bash 字符串截断问题）：

```bash
# 检测 python3 是否可用
python3 --version
```

### 1.3 工作目录

CLI 智能体通常需要指定工作目录：

- `$WORKSPACE_DIR` - Workspace 根目录
- `$TASK_DIR` - Task 目录
- `$RUN_DIR` - Run 目录（输出文件位置）

## 2. 目录结构

```
{template_name}/
├── runner.sh            # 执行入口（必需）
├── trace_writer.py      # JSON 转义辅助脚本（推荐复用）
├── env.sh.template      # 环境变量模板（可选）
└── README.md            # 说明文档（推荐）
```

**建议：** 直接复制 claude_local_coder 作为模板，修改命令部分。

## 3. runner.sh 实现要点

### 3.1 初始化会话 (init)

CLI 智能体通常不需要浏览器会话，init 可以简化：

```bash
do_init() {
  debug_log "开始初始化 CLI 会话"
  
  # CLI 类型不需要真实 session，生成虚拟 ID
  local session_id="cli_session_$(date +%Y%m%d_%H%M%S)"
  
  # 写入 SUMMARY.txt
  {
    echo "SESSION_ID=$session_id"
    echo "STATUS=success"
    echo "SUMMARY=CLI 会话已初始化"
    echo "INIT_RESULT_JSON={\"session_id\":\"$session_id\"}"
  } > "$SUMMARY_FILE"
  
  debug_log "初始化完成: session_id=$session_id"
}
```

### 3.2 发送消息 (send)

```bash
do_send() {
  debug_log "开始发送消息"
  
  # 读取用户消息
  local user_msg=$(cat "$MSG_FILE")
  
  # 写入 model_call_started
  python3 trace_writer.py started "$MSG_FILE"
  
  # 执行 CLI 工具
  local start_time=$(date +%s%3N)
  
  # 示例：调用 claude-code
  cd "$TASK_DIR"
  claude-code "$user_msg" > "$RUN_DIR/cli_output.txt" 2>&1
  
  local end_time=$(date +%s%3N)
  local duration=$((end_time - start_time))
  
  # 检查执行结果
  if [[ $? -eq 0 ]]; then
    local response=$(cat "$RUN_DIR/cli_output.txt")
    
    # 写入 model_call_completed
    echo "$response" > "$RUN_DIR/response_content.txt"
    python3 trace_writer.py completed "$RUN_DIR/response_content.txt"
    
    # 写入 SUMMARY.txt
    {
      echo "SESSION_ID=$SESSION_ID"
      echo "STATUS=success"
      echo "SUMMARY=$(echo "$response" | head -c 100)"
      echo ""
      echo "OUTPUT:"
      echo "$response"
    } > "$SUMMARY_FILE"
  else
    local error=$(cat "$RUN_DIR/cli_output.txt")
    
    # 写入 model_call_failed
    python3 trace_writer.py failed "$error" "$duration"
    
    # 写入 SUMMARY.txt
    {
      echo "SESSION_ID=$SESSION_ID"
      echo "STATUS=failed"
      echo "SUMMARY=执行失败: $error"
    } > "$SUMMARY_FILE"
    
    exit 1
  fi
}
```

### 3.3 用户接管 (takeover)

CLI 类型的 takeover 可以是交互式模式：

```bash
do_takeover() {
  debug_log "用户接管 CLI 会话"
  
  # 启动交互式 CLI
  cd "$TASK_DIR"
  
  echo "用户接管模式已启动，按 Ctrl+C 结束"
  echo "SESSION_ID=$SESSION_ID" >> "$SUMMARY_FILE"
  echo "STATUS=active" >> "$SUMMARY_FILE"
  
  # 运行交互式命令（用户直接操作）
  claude-code --interactive
  
  # Ctrl+C 后继续
  echo "STATUS=completed" >> "$SUMMARY_FILE"
  echo "SUMMARY=用户接管完成" >> "$SUMMARY_FILE"
}
```

## 4. JSON 转义处理

**重要：** CLI 输出可能包含多行文本、代码块、特殊字符，必须正确转义。

使用 trace_writer.py：

```bash
# model_call_started - 从文件读取用户消息
python3 trace_writer.py started "$MSG_FILE"

# model_call_completed - 从文件读取回复
echo "$response" > "$RUN_DIR/response_content.txt"
python3 trace_writer.py completed "$RUN_DIR/response_content.txt"

# model_call_failed - 传入错误信息和耗时
python3 trace_writer.py failed "$error" "$duration_ms"
```

**trace_writer.py 实现：**

```python
#!/usr/bin/env python3
import json
import sys

def write_started(prompt_file):
    with open(prompt_file, 'r') as f:
        prompt = f.read()
    event = {
        "event_type": "model_call_started",
        # ... 其他字段
        "tail": {
            "inputs": [{"data_type": "user_input", "content": prompt}]
        }
    }
    print(json.dumps(event, ensure_ascii=False))

def write_completed(response_file):
    with open(response_file, 'r') as f:
        response = f.read()
    event = {
        "event_type": "model_call_completed",
        # ... 其他字段
        "head": {
            "outputs": [{"data_type": "text", "content": response}]
        }
    }
    print(json.dumps(event, ensure_ascii=False))

if __name__ == '__main__':
    if sys.argv[1] == 'started':
        write_started(sys.argv[2])
    elif sys.argv[1] == 'completed':
        write_completed(sys.argv[2])
```

## 5. 超时处理

CLI 工具可能长时间运行，需要正确处理超时：

```bash
do_send() {
  # 使用 timeout 命令（Linux）
  timeout "$TIMEOUT_SECS" claude-code "$user_msg" > output.txt 2>&1
  
  # macOS 没有 timeout 命令，使用背景进程
  claude-code "$user_msg" > output.txt 2>&1 &
  local pid=$!
  
  local elapsed=0
  while kill -0 $pid 2>/dev/null; do
    if [[ $elapsed -ge $TIMEOUT_SECS ]]; then
      kill $pid 2>/dev/null
      echo "STATUS=timeout" >> "$SUMMARY_FILE"
      python3 trace_writer.py failed "执行超时" "$((TIMEOUT_SECS * 1000))"
      exit 1
    fi
    sleep 1
    elapsed=$((elapsed + 1))
  done
  
  wait $pid
  # 处理结果...
}
```

## 6. registry.yaml 配置

```yaml
templates:
  - template_id: my_cli_agent
    name: 我的 CLI 智能体
    description: 通过命令行工具执行代码生成
    agent_type: cli
    runner_path: external_agents/my_cli_agent/runner.sh
    default_timeout_secs: 600
    custom_env_vars:
      - name: CLI_TOOL
        description: CLI 工具名称
        default: "claude-code"
        required: false
      - name: WORK_DIR
        description: 工作目录（默认为 Task 目录）
        default: ""
        required: false
    capabilities:
      - code_generation
      - file_operations
```

## 7. 跨平台兼容性

### 7.1 macOS vs Linux

| 特性 | macOS | Linux |
|------|-------|-------|
| sed | BSD 版本 | GNU 版本 |
| timeout | 无 | 有 |
| date +%s%3N | 毫秒可能不准 | 支持 |

**解决方案：**

```bash
# 使用 awk 代替 sed
# macOS/Linux 都支持 awk
extract_value() {
  echo "$text" | awk -F'=' '{print $2}'
}

# 使用背景进程代替 timeout
# 上节已展示

# 使用 Python 获取精确时间
get_timestamp_ms() {
  python3 -c "import time; print(int(time.time() * 1000))"
}
```

### 7.2 路径处理

```bash
# 使用 realpath 处理相对路径（Linux）
# macOS 没有 realpath，使用替代方案
get_abs_path() {
  local path="$1"
  if [[ -x "$(command -v realpath)" ]]; then
    realpath "$path"
  else
    # macOS 替代方案
    cd "$(dirname "$path")" && echo "$(pwd)/$(basename "$path")"
  fi
}
```

## 8. 错误处理

### 8.1 使用 set -e

```bash
#!/bin/bash
set -e  # 遇错即退

# 但在需要检查返回值时临时禁用
set +e
some_command
local result=$?
set -e

if [[ $result -ne 0 ]]; then
  # 处理错误
fi
```

### 8.2 详细错误信息

```bash
handle_error() {
  local step="$1"
  local error="$2"
  
  {
    echo "SESSION_ID=$SESSION_ID"
    echo "STATUS=failed"
    echo "SUMMARY=失败于: $step"
    echo "ERROR=$error"
  } > "$SUMMARY_FILE"
  
  debug_log "错误: $step - $error"
  exit 1
}
```

## 9. 调试技巧

### 9.1 写入调试日志

```bash
debug_log() {
  echo "[DEBUG $(date '+%H:%M:%S')] $1" >> "$RUN_DIR/debug.log"
}

# 关键步骤都应记录
debug_log "开始初始化"
debug_log "用户消息长度: $(wc -c < "$MSG_FILE")"
debug_log "CLI 执行开始"
```

### 9.2 保存中间文件

```bash
# 保存 CLI 原始输出
cp output.txt "$RUN_DIR/cli_raw_output.txt"

# 保存处理后的内容
echo "$processed" > "$RUN_DIR/response.txt"
```

### 9.3 常见问题

| 问题 | 解决方案 |
|------|----------|
| CLI 命令找不到 | 检查 PATH，在 env.sh.template 中设置 |
| 输出截断 | 使用文件传递内容，避免 bash 参数限制 |
| 超时未响应 | 检查 timeout 机制是否正确 |
| JSON 格式错误 | 使用 trace_writer.py 处理转义 |
| 权限问题 | 检查 runner.sh 是否有执行权限 |

## 10. 示例参考

- `claude_local_coder/runner.sh` - Claude Code CLI 智能体模板

建议复用其核心结构：
- 初始化流程
- JSON 转义处理
- 错误处理模式
- 调试日志格式

修改核心执行命令即可适配其他 CLI 工具。