# Web 类型外部智能体导入指南

本文档说明如何导入 Web 类型的外部智能体（通过浏览器自动化执行）。

## 1. 前置条件

### 1.1 Chrome 远程调试模式

Web 类型智能体通过 playwright-cli 操作浏览器，需要先启动 Chrome 的远程调试模式：

```bash
# macOS
/Applications/Google\ Chrome.app/Contents/MacOS/Google\ Chrome --remote-debugging-port=9222 --user-data-dir=/tmp/chrome-debug

# Linux
google-chrome --remote-debugging-port=9222 --user-data-dir=/tmp/chrome-debug

# Windows
"C:\Program Files\Google\Chrome\Application\chrome.exe" --remote-debugging-port=9222 --user-data-dir=%TEMP%\chrome-debug
```

**重要提示：**
- 使用独立的 `--user-data-dir` 避免影响正常浏览器配置
- 端口 9222 是默认端口，可在 registry.yaml 中通过 `CDP_ENDPOINT` 配置
- 启动后不要关闭该 Chrome 窗口

### 1.2 playwright-cli 安装

```bash
# 通过 npm 安装
npm install -g playwright-cli

# 或使用 npx（无需安装）
npx playwright-cli --help
```

### 1.3 Python 环境

用于 JSON 转义处理（避免 bash 字符串截断问题）：

```bash
# 检测 python3 是否可用
python3 --version
```

## 2. 目录结构

```
{template_name}/
├── runner.sh            # 执行入口（必需）
├── trace_writer.py      # JSON 转义辅助脚本（推荐复用）
├── env.sh.template      # 环境变量模板（可选）
└── README.md            # 说明文档（推荐）
```

**建议：** 直接复制 kimi-chat 或 opl-chat 作为模板，修改关键部分。

## 3. runner.sh 实现要点

### 3.1 CDP 连接

```bash
# 检查 CDP endpoint 是否可用
pw_cli attach "$CDP_ENDPOINT" 2>&1 || {
  echo "STATUS=failed" >> "$SUMMARY_FILE"
  echo "SUMMARY=无法连接到 Chrome DevTools Protocol" >> "$SUMMARY_FILE"
  exit 1
}
```

### 3.2 页面导航优化

避免不必要的页面跳转（会导致等待时间增加）：

```bash
# 检查当前页面是否已为目标页面
local current_url=$(pw_cli eval "window.location.href" 2>&1 | tail -1)
local current_session_id=$(extract_session_id "$current_url")

if [[ "$current_session_id" != "$session_id" ]]; then
  pw_cli goto "https://example.com/chat/$session_id" 2>&1
  sleep 2
else
  debug_log "已在目标对话页面，跳过导航"
fi
```

### 3.3 模型选择处理

某些对话网站需要先选择模型才能使用：

```bash
check_and_select_model() {
  local model_status=$(pw_cli eval "document.querySelector('.model-status')?.textContent" 2>&1 | tail -1)
  
  # 已选择模型
  if [[ "$model_status" == *"已选择"* ]]; then
    return 0
  fi
  
  # 需要选择模型
  if [[ "$model_status" == *"选择模型"* ]]; then
    if [[ -n "$DEFAULT_MODEL" ]]; then
      pw_cli click "button:has-text('选择模型')" 2>&1
      sleep 1
      pw_cli click "text=$DEFAULT_MODEL" 2>&1
      sleep 1
      return 0
    else
      debug_log "未配置 DEFAULT_MODEL，无法自动选择"
      return 1
    fi
  fi
}
```

### 3.4 消息输入（tiptap/ProseMirror 编辑器）

现代编辑器使用 contenteditable div 而非 textarea：

```bash
# 获取编辑器元素
pw_cli eval "document.querySelector('.ProseMirror')?.focus()" 2>&1

# 输入内容（使用 fill 会清空原有内容）
pw_cli fill ".ProseMirror" "$user_msg" 2>&1

# 或使用 type（追加内容）
pw_cli type ".ProseMirror" "$user_msg" 2>&1
```

### 3.5 发送按钮点击

```bash
# 检查发送按钮是否可用
pw_cli eval "document.querySelector('.send-button:not([disabled])')?.click()" 2>&1
```

### 3.6 等待回复完成

```bash
# 等待回复生成（检测加载状态消失）
wait_for_response() {
  local timeout="$TIMEOUT_SECS"
  local start_time=$(date +%s)
  
  while true; do
    local elapsed=$(( $(date +%s) - start_time ))
    if [[ $elapsed -ge $timeout ]]; then
      echo "STATUS=timeout" >> "$SUMMARY_FILE"
      exit 1
    fi
    
    # 检查是否还在生成
    local is_generating=$(pw_cli eval "document.querySelector('.generating') !== null" 2>&1 | tail -1)
    if [[ "$is_generating" != "true" ]]; then
      break
    fi
    
    sleep 1
  done
}
```

### 3.7 提取回复内容

```bash
# 提取最后一条回复
extract_response() {
  pw_cli eval "document.querySelectorAll('.response-block')[-1]?.textContent" 2>&1 | tail -1
}
```

## 4. JSON 转义处理

**重要：** 不要在 bash 中直接构建 JSON 字符串，会导致换行符截断。

使用 trace_writer.py：

```bash
# model_call_started
python3 trace_writer.py started "$MSG_FILE"

# model_call_completed
echo "$response_content" > "$RUN_DIR/response_content.txt"
python3 trace_writer.py completed "$RUN_DIR/response_content.txt"
```

## 5. registry.yaml 配置

```yaml
templates:
  - template_id: my_web_agent
    name: 我的 Web 智能体
    description: 通过浏览器自动化执行对话
    agent_type: web
    runner_path: external_agents/my_web_agent/runner.sh
    default_timeout_secs: 300
    custom_env_vars:
      - name: CDP_ENDPOINT
        description: Chrome DevTools Protocol 端点
        default: "http://localhost:9222"
        required: true
      - name: DEFAULT_MODEL
        description: 默认使用的模型（如网站需要选择）
        default: ""
        required: false
    capabilities:
      - web_automation
      - dialogue
```

## 6. macOS/Linux 兼容性

**注意：** macOS 的 sed 是 BSD 版本，不支持 `\1` 反向引用。

解决方案：

```bash
# 使用 awk 代替 sed
extract_session_id() {
  local url="$1"
  echo "$url" | awk '{split($0, a, "/c/"); split(a[2], b, "?"); print b[1]}'
}

# 或使用 sed -E（扩展正则）
echo "$url" | sed -E 's/.*\/c\/([^?]+).*/\1/'
```

## 7. 调试技巧

### 7.1 写入调试日志

```bash
debug_log() {
  echo "[DEBUG $(date '+%H:%M:%S')] $1" >> "$RUN_DIR/debug.log"
}
```

### 7.2 查看页面状态

```bash
# 获取页面 snapshot（HTML）
pw_cli snapshot > "$RUN_DIR/page_snapshot.html"

# 执行 JavaScript 并查看结果
pw_cli eval "document.readyState" 2>&1
```

### 7.3 常见问题

| 问题 | 解决方案 |
|------|----------|
| CDP 连接失败 | 检查 Chrome 是否以远程调试模式启动 |
| 页面导航超时 | 检查网络，或增加 sleep 等待时间 |
| 消息发送失败 | 检查编辑器选择器是否正确 |
| 回复提取失败 | 检查回复元素选择器，使用 snapshot 分析 |
| JSON 格式错误 | 使用 trace_writer.py 处理转义 |

## 8. 示例参考

- `kimi-chat/runner.sh` - Kimi 网站对话智能体
- `opl-chat/runner.sh` - OPL 网站对话智能体（含模型选择）

建议复用这些 runner.sh 的核心逻辑，修改：
- 目标 URL
- 元素选择器
- 模型选择逻辑（如需要）