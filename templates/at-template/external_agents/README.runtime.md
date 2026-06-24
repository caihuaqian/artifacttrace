# External Agent 运行时环境

本文档描述 runner.sh 可使用的环境变量，以及框架如何调用 runner.sh 的执行过程。

## 0. 命令与框架调用入口

runner.sh 的五个命令与框架的交互入口如下：

| 命令 | 框架调用入口 | 状态 | 说明 |
|------|--------------|------|------|
| `init` | `external_agent` tool (action=create) | ✅ 已实现 | 创建 Agent 实例时自动调用 init |
| `send` | `runs.start` API | ✅ 已实现 | 用户启动 Run 时调用 send 发送消息 |
| `update-context` | 待接入 | 📌 已确认协议 | 向已有 session 注入历史摘要和最近对话 |
| `takeover` | 待设计 | ⏳ 待实现 | 用户手动接管会话 |
| `status` | 待设计 | ⏳ 待实现 | 查询 session 状态 |

**已实现的调用链：**

```
init:
  用户 → WebSocket: external_agent(action=create) → external_agent tool → runner.sh init

send:
  用户 → WebSocket: runs.start → runs.start handler → loop_impl → runner.sh send
```

**待实现的调用入口建议：**

```
update-context:
  建议: WebSocket: external_agent(action=update-context) 或新增 runs.update-context API
  输入: HISTORY_SUMMARY_FILE + RECENT_CONVERSATION_FILE

takeover:
  建议: WebSocket: external_agent(action=takeover) 或前端直接调用

status:
  建议: WebSocket: external_agent(action=status) 或 external_agents.get API 扩展
```

---

## 1. 环境变量来源

环境变量由两个来源合并：

### 1.1 框架生成（每次执行）

框架在创建 Run 目录时自动生成以下变量，对应 Prompt 构建 7 层架构：

#### Layer 1: Identity（我是谁）

| 变量名 | 来源 | 说明 |
|--------|------|------|
| `RUN_ID` | 框架生成 | 格式 `run_YYYYMMDD_HHMMSS_XXXX` |
| `AGENT_ID` | SessionYaml | Agent 实例 ID |
| `AGENT_TYPE` | SessionYaml | 从模板继承：`cli` 或 `web` |
| `AGENT_TEMPLATE_ID` | SessionYaml | 模板 ID |

#### Layer 2/3: History（历史信息）

| 变量名 | 来源 | 说明 | 命令 |
|--------|------|------|------|
| `HISTORY_SUMMARY_FILE` | 框架生成 | `$INPUT_DIR/history_summary.md`，压缩的历史摘要 | send, update-context |
| `RECENT_CONVERSATION_FILE` | 框架生成 | `$INPUT_DIR/recent_conversation.md`，最近完整对话 | send, update-context |

#### Layer 4: Task Context（任务上下文）

| 变量名 | 来源 | 说明 | 命令 |
|--------|------|------|------|
| `TASK_ID` | 框架计算 | Task ID | 所有命令 |
| `TASK_DIR` | 框架计算 | Task 目录路径 | 所有命令 |
| `TASK_FILE` | 框架计算 | `$TASK_DIR/TASK.md` | 所有命令 |
| `SKILLS_FILE` | 框架计算 | `$TASK_DIR/SKILLS.md` | 所有命令 |
| `INJECTION_PLAN_FILE` | 框架生成 | `$INPUT_DIR/injection_plan.json`，上下文注入计划 | send |

#### Layer 5: Environment（工作环境）

| 变量名 | 来源 | 说明 |
|--------|------|------|
| `WORKSPACE_DIR` | 框架传入 | Workspace 根目录 |
| `CWD` | 框架传入 | 当前工作目录（通常是 $TASK_DIR） |

#### Layer 6: Working Set（注入文件）

通过 `INJECTION_PLAN_FILE` 指定，runner.sh 需解析 JSON 并加载对应文件。

#### Layer 7: User Request（用户请求）

| 变量名 | 来源 | 说明 | 命令 |
|--------|------|------|------|
| `MSG_FILE` | 框架创建 | `$INPUT_DIR/msg.md`，用户消息 | init, send |
| `SELECTED_CONTENT_FILE` | 框架创建 | `$INPUT_DIR/selected_content.md`，用户选中内容 | send |

#### Run & Session 管理

| 变量名 | 来源 | 说明 |
|--------|------|------|
| `RUN_DIR` | 框架创建 | `$TASK_DIR/.at/run/$RUN_ID` |
| `INPUT_DIR` | 框架创建 | `$RUN_DIR/input` |
| `OUTPUT_DIR` | 框架创建 | `$RUN_DIR/output` |
| `LOG_DIR` | 框架创建 | `$RUN_DIR/log` |
| `STATE_DIR` | 框架创建 | `$RUN_DIR/state` |
| `TIMEOUT_SECS` | SessionYaml | 从模板继承，默认 300 秒 |
| `SESSION_ID` | SessionYaml | 从 custom_env_vars 读取（init 后才有） |
| `SESSION_YAML_FILE` | 框架创建 | `$WORKSPACE_DIR/.at/external_agents/{agentId}.yaml` |

---

**提示词构建七层参考：**

| 层次 | 环境变量/文件 | 语义 | runner.sh 使用 |
|------|---------------|------|----------------|
| Layer 1 | `AGENT_ID` + `AGENT_TEMPLATE_ID` | 你是谁 | init 时传递身份信息 |
| Layer 2 | `HISTORY_SUMMARY_FILE` | 过去发生了什么 | update-context 时同步，不每次 send |
| Layer 3 | `RECENT_CONVERSATION_FILE` | 刚才做了什么 | update-context 时同步，不每次 send |
| Layer 4 | `TASK_FILE` + `SKILLS_FILE` + `INJECTION_PLAN_FILE` | 这次要做什么 | send 时传递任务背景 |
| Layer 5 | `WORKSPACE_DIR` + `CWD` | 在哪做 | init 时传递环境信息 |
| Layer 6 | `INJECTION_PLAN_FILE` 中的文件 | 正在编辑什么 | send 时核心上下文来源 |
| Layer 7 | `MSG_FILE` + `SELECTED_CONTENT_FILE` | 现在想要什么 | send 时必须传递 |

---

**runner.sh 使用示例：**

```bash
# Layer 1: Agent 身份（用于 init，告诉目标智能体它的昵称和多智能体协作背景）
identity="你的昵称是 $AGENT_ID（模板: $AGENT_TEMPLATE_ID）。
你正在参与多智能体框架 ArtifactTrace 的协作。
@阿排 是内置主智能体，负责规划和协调。
当阿排需要你的专业能力时，会通过 @$AGENT_ID 调用你。"

# 根据智能体类型补充文件访问说明
if [[ "$AGENT_TYPE" == "web" ]]; then
  identity+="\n\n注意：你是 Web 智能体，无法直接访问本地文件。
框架会通过上传文件和提示词同步的方式传递文件给你。"
elif [[ "$AGENT_TYPE" == "cli" ]]; then
  identity+="\n\n注意：你是 CLI 智能体，可以直接访问本地文件系统。
工作目录: $CWD"
fi

# ===== send 命令核心层级 =====

# Layer 4: Task 上下文
if [[ -f "$TASK_FILE" ]]; then
  task=$(cat "$TASK_FILE")
fi

# Layer 6: 注入文件（核心！解析 injection_plan.json）
if [[ -f "$INJECTION_PLAN_FILE" ]]; then
  # 参考 README.prompt_best_practice.md 中的 load_injection_plan_files 函数
  injected_files=$(python3 -c "...")
fi

# Layer 7: 用户请求
prompt=$(cat "$MSG_FILE")

# Layer 7: 选中代码（如有）
if [[ -f "$SELECTED_CONTENT_FILE" ]]; then
  selected=$(cat "$SELECTED_CONTENT_FILE")
fi

# ===== update-context 命令层级 =====

# Layer 2: 历史摘要（用于 update-context）
if [[ -f "$HISTORY_SUMMARY_FILE" ]]; then
  history_summary=$(cat "$HISTORY_SUMMARY_FILE")
fi

# Layer 3: 最近对话（用于 update-context）
if [[ -f "$RECENT_CONVERSATION_FILE" ]]; then
  recent_conv=$(cat "$RECENT_CONVERSATION_FILE")
fi
```

---

### 1.2 Session 持久化（跨执行保持）

从 `{agentId}.yaml` 的 `custom_env_vars` 字段读取：

**Session YAML 示例（`.at/external_agents/{agentId}.yaml`）：**

```yaml
agent_id: opl_reviewer
template_id: opl_chat
status: ready
agent_type: web
runner_path: external_agents/opl-chat/runner.sh
default_timeout_secs: 300
custom_env_vars:
  SESSION_ID: 8d5306c4-2218-450c-baa8-b05bcebffcf5
  DEFAULT_MODEL: gpt-5.5
  CDP_ENDPOINT: http://localhost:9223
last_run_id: run_20260428_025703_f977
```

**变量生命周期：**

```
初始化 Session:
  用户: 指定 agent_id + template_id + custom_env_vars（如 DEFAULT_MODEL）
  框架: 创建 {agentId}.yaml，存储 custom_env_vars（不含 SESSION_ID）

第一次执行（init）:
  框架: env.sh 中 SESSION_ID=""（空）
  runner.sh: init → 写入 custom_env_vars.sh（包含 SESSION_ID）
  框架: 解析 custom_env_vars.sh → 存入 yaml 的 custom_env_vars

后续执行（send/update-context/takeover/status）:
  框架: 从 custom_env_vars.SESSION_ID 读取 → 写入 env.sh
  框架: 从 custom_env_vars 读取其他变量 → 写入 env.sh
  runner.sh: 从 env.sh 读取所有变量 → 执行
```

### 1.3 env.sh 生成流程

框架在每次执行前生成 `$RUN_DIR/env.sh`：

**生成顺序：**
1. 先写入框架生成的内置变量
2. 从 SessionYaml 读取 custom_env_vars（包含 SESSION_ID 和用户自定义变量）
3. 合并写入 env.sh

## 2. 框架运行时支持

### 2.1 Trace Watcher（实时事件推送）

框架启动 Trace Watcher 线程，监控 `$RUN_DIR/trace.jsonl` 的增量变化：

**工作机制：**
- 每 100ms 检查文件大小变化
- 读取新增字节，按行处理（跳过不完整行）
- 解析 JSONL 中的 TraceEvent
- 推送 `model_call_*` 事件到 WebSocket

**runner.sh 需要配合：**
- 及时写入 trace 事件（不要等到最后才写）
- 每条事件必须是完整的 JSON 行

### 2.2 取消支持

框架通过 `cancel_flag` 支持取消外部智能体执行：

**取消流程：**
1. 用户触发取消（前端 stop 按钮）
2. 框架设置 `cancel_flag = true`
3. PTY executor 发送 SIGTERM 到 runner.sh 进程
4. Trace Watcher 补齐 `failed` 事件

**runner.sh 需要配合：**
- 捕获 SIGTERM 信号，优雅退出

```bash
trap 'exit 130' SIGTERM
```

### 2.3 输出文件约定

**标准输出目录：**

```
$OUTPUT_DIR/
├── return.json           # 必需：执行结果
├── custom_env_vars.sh    # init 时必需：持久化变量
├── full_message.md       # 可选：完整回复
├── takeover.sh           # takeover 时生成
├── status.json           # status 时生成
├── file_updates.json     # 可选：文件变更
└── artifacts/            # 可选：产物目录
```

**return.json 格式：**

```json
{
  "runId": "run_xxx",
  "agentId": "claude_code_local",
  "status": "completed",
  "sessionId": "session_xxx",
  "summary": "已完成 T-03，实现了核心功能并修改 3 个文件。",
  "fullMessagePath": "output/full_message.md",
  "fileUpdatesPath": "output/file_updates.json",
  "artifactsDir": "output/artifacts",
  "nextActionHint": "请 review 文件变更。"
}
```

**status 取值：**

| 状态 | 说明 |
|------|------|
| `completed` | 执行完成 |
| `failed` | 执行失败 |
| `running` | 仍在运行 |
| `blocked` | 遇到阻塞 |
| `takeover_ready` | 已生成接管入口 |
| `timeout` | 超时 |

### 2.4 运行目录结构

**命令执行前（框架创建）：**

```
$RUN_DIR/
├── env.sh              # 框架生成
├── input/              # 输入目录
│   ├── msg.md          # 用户消息
│   ├── history_summary.md     # send/update-context 时
│   ├── recent_conversation.md # send/update-context 时
│   └── selected_content.md
├── output/             # 输出目录（空）
├── log/                # 日志目录
└── state/              # 状态目录
```

**命令执行后（runner.sh 写入）：**

```
$RUN_DIR/
├── env.sh
├── input/
├── output/
│   ├── return.json     # 执行结果
│   ├── custom_env_vars.sh  # init 时
│   └── ...
├── log/
│   └── debug.log       # 可选
├── state/
└── trace.jsonl         # send/update-context 时
```

## 3. 执行生命周期

### 3.1 init 命令流程

**调用入口：** `external_agent` tool (action=create)

通过阿排调用 `external_agent` tool 创建外部 agent 实例：

```
阿排
    │
    │  tool: external_agent
    │  action: create
    │  template_id: kimi_chat
    │  agent_id: my_kimi
    │  env_vars: { DEFAULT_MODEL: "gpt-5.5" }
    │
    ▼
external_agent tool (execute_create)
    │
    │  1. 读取 registry.yaml，验证 template_id
    │  2. 创建 {agentId}.yaml（状态: uninitialized）
    │  3. 创建 $RUN_DIR 目录结构
    │  4. 写入 env.sh（SESSION_ID 空）
    │  5. 启动 PTY 执行 runner.sh init
    │
    ▼
runner.sh init
    │
    │  1. 初始化外部系统（打开 Kimi 页面/启动 CLI）
    │  2. 创建新会话，获取 SESSION_ID
    │  3. 写入 OUTPUT_DIR/custom_env_vars.sh
    │     export SESSION_ID="xxx"
    │     export OTHER_VAR="..."
    │
    ▼
框架
    │
    │  1. PTY 退出 → 读取 custom_env_vars.sh
    │  2. 解析 export 语句 → 存入 {agentId}.yaml 的 custom_env_vars
    │  3. 更新状态: ready
    │
    ▼
返回创建结果（agent_id, status: ready）
```

### 3.2 send 命令流程

**调用入口：** `runs.start` API

用户通过 WebSocket 发送 `runs.start` 启动对话：

```
用户
    │
    │  WebSocket: runs.start
    │  task_id: 04-20-skilltest
    │  agent_id: my_kimi  (外部 agent)
    │  prompt: "帮我分析这个代码..."
    │
    ▼
runs.start handler
    │
    │  1. 检测 agent_id 是外部 agent（读取 {agentId}.yaml）
    │  2. 调用 external_loop 执行
    │
    ▼
loop_impl.rs (external_loop)
    │
    │  1. 创建 $RUN_DIR 目录
    │  2. 写入 env.sh（从 yaml 读取 SESSION_ID）
    │  3. 写入 input files:
    │     - msg.md (用户消息)
    │     - history_summary.md (历史摘要)
    │     - recent_conversation.md (最近对话)
    │  4. 启动 PTY 执行 runner.sh send
    │  5. 启动 Trace Watcher 监控 trace.jsonl
    │
    ▼
runner.sh send
    │
    │  1. 从 $MSG_FILE 读取用户消息
    │  2. 使用 $SESSION_ID 恢复会话
    │  3. 发送消息，等待回复
    │  4. 写入 trace.jsonl:
    │     - model_call_started
    │     - model_call_completed (或 failed)
    │  5. 写入 OUTPUT_DIR/return.json
    │
    ▼
Trace Watcher (实时)
    │
    │  监控 trace.jsonl 增量 → 解析事件 → 推送到 WebSocket
    │
    ▼
框架
    │
    │  1. runner.sh 退出 → Trace Watcher 退出
    │  2. 读取 return.json → 返回结果
    │
    ▼
返回回复内容给用户
```

### 3.3 update-context 命令流程

**调用入口：** AgentStatusBar 菜单 → "同步上下文"

用户在右上角 AgentStatusBar 点击外部 agent，弹出菜单，选择"同步上下文"：

```
用户
    │
    │  AgentStatusBar → 点击外部 agent → 菜单 → "同步上下文"
    │
    ▼
前端
    │
    │  WebSocket: external_agent.update_context
    │  agent_id: my_kimi
    │  同步最新历史摘要和最近对话
    │
    ▼
external_agent.update_context handler
    │
    │  1. 创建 $RUN_DIR 目录
    │  2. 写入 env.sh（从 yaml 读取 SESSION_ID）
    │  3. 写入 INPUT_DIR/history_summary.md
    │  4. 写入 INPUT_DIR/recent_conversation.md
    │  5. 启动 PTY 执行 runner.sh update-context
    │
    ▼
runner.sh update-context
    │
    │  1. 从 $HISTORY_SUMMARY_FILE 读取历史摘要
    │  2. 从 $RECENT_CONVERSATION_FILE 读取最近对话
    │  3. 使用 $SESSION_ID 恢复会话
    │  4. 注入上下文到外部 agent
    │  5. 写入 RUN_DIR/trace.jsonl
    │  6. 写入 OUTPUT_DIR/return.json
    │
    ▼
框架
    │
    │  PTY 退出 → 读取 return.json → 返回结果
    │
    ▼
前端显示 toast: "上下文已同步"
```

### 3.4 status 命令流程

**调用入口：** `external_agent.list` 时自动触发

当用户查询外部 agent 列表时，自动调用 status 获取当前状态：

```
阿排/用户
    │
    │  tool: external_agent
    │  action: list
    │
    ▼
external_agent tool (execute_list)
    │
    │  1. 遍历 {agentId}.yaml 文件
    │  2. 对每个 agent:
    │     - 读取 yaml 中的状态（ready/uninitialized/init_failed）
    │     - 如果需要实时状态，调用 runner.sh status
    │  3. 返回列表
    │
    ▼
AgentStatusBar 菜单显示状态
```

**状态类型：**

| 状态 | 说明 | 显示颜色 |
|------|------|----------|
| `uninitialized` | 未初始化（刚创建） | 灰色 |
| `ready` | 已就绪，可接收任务 | 绿色 |
| `running` | 正在执行任务 | 蓝色（动态） |
| `failed` | 上次执行失败 | 红色 |
| `init_failed` | 初始化失败 | 红色 |

菜单中显示：
```
┌─────────────────────────────┐
│ my_kimi        ● ready      │
│ opl_reviewer   ● running    │
│ local_coder    ● failed     │
├─────────────────────────────┤
│ 同步上下文                   │
│ 用户接管                     │
│ 查看详情                     │
└─────────────────────────────┘
```

### 3.5 takeover 命令流程

**调用入口：** AgentStatusBar 菜单 → "用户接管"

用户在菜单中选择"用户接管"，根据 agent 类型显示不同提示：

**CLI 类型 agent：**

```
用户
    │
    │  菜单 → "用户接管"
    │
    ▼
前端
    │
    │  WebSocket: external_agent.takeover
    │  agent_id: local_coder
    │
    ▼
框架
    │
    │  1. 创建 $RUN_DIR 目录
    │  2. 写入 env.sh（从 yaml 读取 SESSION_ID）
    │  3. 启动 PTY 执行 runner.sh takeover
    │
    ▼
runner.sh takeover
    │
    │  CLI 类型: 生成接管命令
    │  写入 OUTPUT_DIR/takeover.sh:
    │     #!/bin/bash
    │     cd "$WORKSPACE_DIR"
    │     claude --resume session_xxx
    │
    ▼
框架
    │
    │  读取 takeover.sh → 返回命令内容
    │
    ▼
前端 toast:
┌─────────────────────────────────────────────┐
│ 请打开命令行，粘贴以下命令：                  │
│                                              │
│ cd /workspace && claude --resume session_xxx │
│                                              │
│ [复制命令]                                   │
└─────────────────────────────────────────────┘
```

**Web 类型 agent：**

```
runner.sh takeover
    │
    │  Web 类型: 生成会话 URL
    │  写入 OUTPUT_DIR/takeover.sh:
    │     # URL for takeover
    │     https://kimi.moonshot.cn/chat/session_xxx
    │
    ▼
框架
    │
    │  读取 URL → 复制到系统剪贴板
    │
    ▼
前端 toast:
┌─────────────────────────────────────────────┐
│ 请打开浏览器，URL 已复制到剪贴板：            │
│                                              │
│ https://kimi.moonshot.cn/chat/session_xxx    │
│                                              │
│ [打开浏览器]                                 │
└─────────────────────────────────────────────┘
```

### 3.6 取消流程

```
用户: 点击 stop 按钮
框架: 设置 cancel_flag → 发送 SIGTERM
Trace Watcher: 补齐 failed 事件 → 推送到 WebSocket
runner.sh: 收到 SIGTERM → 优雅退出
框架: 返回取消状态
```

---

## 4. Runner.sh 最佳实践

### 4.0 跨平台兼容性：避免使用行为不一致的工具

**重要原则：runner.sh 必须在 macOS 和 Linux 上都能正常运行**

以下 shell 工具在 macOS 和 Linux 上行为不一致，**不要使用**：

| 工具 | 问题 | 替代方案 |
|------|------|----------|
| `grep -o '- pattern'` | macOS 上 `-` 被误当作选项 | 使用 Python `re.search()` |
| `sed -i` | macOS 需要 `sed -i ''`，Linux 直接用 `sed -i` | 使用 Python 文件读写 |
| `date +%s%3N` | macOS 不支持 `%3N` 毫秒 | 使用 `perl -MTime::HiRes` 或 Python |
| `echo -e` | macOSBSD echo 与 Linux GNU echo 行为不同 | 使用 `printf` 或 Python |
| `read -d` | macOS 不支持 `-d` 选项 | 使用 Python |

**推荐：复杂解析逻辑使用 Python**

```bash
# ❌ 不要使用 grep/sed 解析复杂格式
target_tab_index=$(echo "$tab_list" | grep "$target_url" | sed -n 's/.*- \([0-9]*\):.*/\1/p')

# ✅ 使用 Python 解析（跨平台稳定）
target_tab_index=$(python3 << PYEOF
import re
tab_list = '''$tab_list'''
target_url = '$target_url'
for line in tab_list.split('\n'):
    if target_url in line:
        match = re.search(r'- (\d+):', line)
        if match:
            print(match.group(1))
            break
PYEOF
)
```

**runner.sh 中已提供的跨平台兼容函数：**

```bash
# 获取毫秒时间戳（已处理 macOS/Linux 差异）
get_timestamp_ms() {
  if [[ "$OSTYPE" == "darwin"* ]]; then
    perl -MTime::HiRes=time -e 'printf "%.0f\n", time * 1000'
  else
    date +%s%3N
  fi
}

# 生成 UUID（已处理 macOS/Linux 差异）
generate_uuid() {
  if [[ "$OSTYPE" == "darwin"* ]]; then
    uuidgen | tr '[:upper:]' '[:lower:]'
  else
    python3 -c "import uuid; print(str(uuid.uuid4()))"
  fi
}
```

### 4.1 回复完成检测

**❌ 不可靠的方式：**
- 检测 "思考已完成" 数量变化
- 检测 `document.body.innerText.length` 长度稳定

**✅ 可靠的方式：检测 DOM 元素出现**

Kimi 回复过程中和完成后，DOM 结构有明显差异：

| 状态 | `.segment-assistant-actions` | `.icon-button` 数量 |
|------|------------------------------|---------------------|
| 生成中 | 不存在 | 0 |
| 完成 | 存在 | > 0 |

**检测代码示例：**

```javascript
const segments = document.querySelectorAll('.segment-content');
const lastSegment = segments[segments.length - 1];
const iconButtons = lastSegment.querySelectorAll('.icon-button');
// iconButtons.length > 0 表示回复完成
```

### 4.2 回复内容提取

不同外部智能体的 DOM 结构不同，需要针对性实现。基本原则：

1. **使用具体 DOM 选择器**，不要依赖文本分割（如 "思考已完成"）
2. **注意多个同类型元素**：`querySelector` 返回第一个匹配，可能不是目标元素
3. **使用 `:scope >` 选择器获取直接子元素**，避免匹配嵌套元素
4. **参考各模板的 `README.best_practice.md`** 了解具体实现

### 4.3 Trace 事件写入时机

**❌ 错误方式：回复完成后一次性写入 started + completed**

```python
# 不要这样做！
with open(trace_file, "a") as f:
    f.write(json.dumps(started_event) + "\n")
    f.write(json.dumps(completed_event) + "\n")
```

**✅ 正确方式：started 立即写入，completed 完成后写入**

```
发送消息 → 立即写入 model_call_started → 等待回复 → 写入 model_call_completed
```

这样框架可以实时追踪进度，前端可以显示"正在生成"状态。

### 4.4 提示词构建：使用 XML 标签分隔

**❌ 混乱的方式：直接拼接**

```bash
# 不要这样做！
full_prompt="$task_context\n\n$injected_files\n\n$prompt"
```

**✅ 清晰的方式：用 XML 标签分隔各层**

```xml
<task_context>
# TASK - 硕士论文评审
...
</task_context>

<injected_files>
用户正在编辑的文件: src/main.py（已上传）
任务相关文件: TASK.md（内容已嵌入上下文）
</injected_files>

<user_request>
在不？
</user_request>

<selected_content>
...
</selected_content>
```

**注意：** `<injected_files>` 只显示文件说明（哪个文件在编辑、相关），不显示具体内容。文件原始内容以附件形式上传。

### 4.5 文件上传与发送时机

**重要原则：文件解析期间发送按钮禁用，必须等待解析完成**

```
上传文件 → 文件开始解析 → 发送按钮禁用 → 等待...
                                    ↓
                              解析完成 → 发送按钮可用 → 点击发送
```

**实现要点：**

1. 上传文件后，检测发送按钮状态（cursor、opacity）
2. 发送按钮禁用时：`cursor: not-allowed` 或 `opacity: 0.5`
3. 发送按钮可用时：`cursor: pointer` 且 `opacity: 1`
4. 循环检测直到发送按钮可用，最大等待 30 秒

**完整流程：**

```bash
# 1. 上传文件
pw_cli upload "$file_path"

# 2. 填充消息（不要用 --submit，可能立即失败）
pw_cli fill "getByRole('textbox')" "$prompt"

# 3. 等待发送按钮可用
while [[ $waited -lt $max_wait ]]; do
  send_btn_ready=$(pw_cli eval "() => {
    const sendContainer = document.querySelector('.send-button-container');
    const style = window.getComputedStyle(sendContainer);
    if (style.cursor === 'pointer' && style.opacity === '1') return 'ready';
    return 'waiting';
  }" | ...)
  if [[ "$send_btn_ready" == "ready" ]]; then
    break
  fi
  sleep 1
done

# 4. 点击发送
pw_cli click ".send-button-container"
```

### 4.6 特殊状态检测与处理

外部智能体可能返回非正常回复，需要识别并标记：

**常见特殊状态：**

| 状态 | Kimi 提示 | 特征 |
|------|----------|------|
| `context_full` | "你和 Kimi 聊得太长啦，发起一个新会话试试吧" | 无 `.markdown-container` |

**检测逻辑：**

```bash
# 如果没有 markdown-container，从 contentBox 直接获取
reply_content=$(pw_cli eval "() => {
  const contentBox = lastSegment.querySelector('.segment-content-box');
  const md = contentBox.querySelector(':scope > .markdown-container');
  if (md) return md.innerText.trim();
  return contentBox.innerText.trim();  // 特殊情况
}")

# 检测特殊状态
if [[ "$reply_content" =~ "聊太长" ]] || [[ "$reply_content" =~ "新会话" ]]; then
  special_status="context_full"
fi
```

**自动更新 Session 状态：**

当检测到特殊状态时，runner.sh 可以直接更新 Session YAML 文件，前端会实时显示：

```bash
# env.sh 提供 SESSION_YAML_FILE 环境变量
if [[ "$special_status" == "context_full" ]]; then
  # 用 awk 更新 yaml 状态（跨平台稳定，比 sed 更可靠）
  awk '/^status:/ {print "status: contextfull"; next} {print}' \
    "$SESSION_YAML_FILE" > "$SESSION_YAML_FILE.tmp" && \
    mv "$SESSION_YAML_FILE.tmp" "$SESSION_YAML_FILE"
fi
```

---
