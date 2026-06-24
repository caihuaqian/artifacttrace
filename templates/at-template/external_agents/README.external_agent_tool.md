# External Agent Tool - 创建流程详解

本文档说明 `external_agent` 工具的 `create` action 流程。

## 1. 工具概述

`external_agent` 工具用于管理外部智能体实例，提供三个 action：

| Action | 说明 |
|--------|------|
| `list` | 列出当前 Task 已创建的实例 |
| `list_template` | 列出可用模板（从 registry.yaml） |
| `create` | 创建新实例（执行 runner.sh init） |

## 2. create 流程详解

### 2.1 参数要求

```json
{
  "action": "create",
  "template_id": "opl_chat",      // 必填：模板 ID
  "agent_id": "opl_reviewer",     // 必填：实例 ID（用于 @引用）
  "env_vars": {                   // 可选：自定义环境变量
    "DEFAULT_MODEL": "gpt-5.5",
    "CDP_ENDPOINT": "http://localhost:9223"
  }
}
```

### 2.2 执行步骤

```
步骤 1: 创建目录
  → 创建 $TASK_DIR/.at/external_agents/ 目录

步骤 2: 检查重复
  → 检查 {agent_id}.yaml 是否已存在
  → 存在则报错：agent_id already exists

步骤 3: 加载模板
  → 读取 $WORKSPACE/external_agents/registry.yaml
  → 验证 template_id 存在
  → 提取模板信息：runner_path、agent_type、default_timeout_secs、custom_env_vars

步骤 4: 解析路径
  → runner_path 支持三种格式：
     - workspace://external_agents/opl-chat/runner.sh → $WORKSPACE/external_agents/...
     - /absolute/path/runner.sh → 直接使用
     - external_agents/opl-chat/runner.sh → $WORKSPACE/external_agents/...
  → 检查 runner.sh 文件是否存在

步骤 5: 合并环境变量
  → 解析用户传入的 env_vars
  → 验证模板定义的 required 变量是否设置
  → 合并默认值（用户值优先，其次模板默认值）
  → 生成最终 custom_env_vars

步骤 6: 执行 runner.sh init
  → 创建临时目录：$TASK_DIR/.at/external_agents/{agent_id}_init_tmp/
  → 生成 env.sh（内置变量 + custom_env_vars）
  → 执行：bash runner.sh init
  → 捕获 stdout/stderr 写入文件

步骤 7: 解析 init 结果
  → 读取 $OUTPUT_DIR/custom_env_vars.sh
  → 解析所有 KEY=VALUE 变量
  → 合并到 {agent_id}.yaml 的 custom_env_vars（init 返回值优先）

步骤 8: 创建 {agentId}.yaml
  → 写入 $TASK_DIR/.at/external_agents/{agent_id}.yaml
  → 包含：agent_id、template_id、status、custom_env_vars 等

步骤 9: 清理临时目录
  → init 成功：删除临时目录
  → init 失败：保留临时目录（用于调试）

步骤 10: 返回结果
  → 成功：返回 agent_id、status="initialized"、init_result
  → 失败：返回 stdout/stderr/debug.log 用于诊断
```

## 3. 文件位置

### 3.1 输入文件

| 文件 | 位置 | 说明 |
|------|------|------|
| registry.yaml | `$WORKSPACE/external_agents/registry.yaml` | 模板定义 |
| runner.sh | `$WORKSPACE/external_agents/{template}/runner.sh` | 执行入口 |

### 3.2 输出文件

| 文件 | 位置 | 说明 |
|------|------|------|
| {agent_id}.yaml | `$TASK_DIR/.at/external_agents/{agent_id}.yaml` | 实例配置 |
| init_stdout.txt | 临时目录（失败时保留） | runner.sh stdout |
| init_stderr.txt | 临时目录（失败时保留） | runner.sh stderr |

### 3.3 {agent_id}.yaml 结构示意

```yaml
agent_id: opl_reviewer
template_id: opl_chat
status: initialized          # uninitialized / initialized / init_failed / ready
created_at: 2026-04-28T02:53:44Z
created_by: 阿排
task_dir: ./tasks/04-20-skilltest
agent_type: web              # cli / web
runner_path: external_agents/opl-chat/runner.sh
workspace_dir: /Users/xxx/workspace
default_timeout_secs: 300
custom_env_vars:
  SESSION_ID: 8d5306c4-2218-450c-baa8-b05bcebffcf5
  DEFAULT_MODEL: gpt-5.5
  CDP_ENDPOINT: http://localhost:9223
last_run_id: init_20260428_025344
last_run_summary: null
last_run_at: null
```

## 4. 环境变量传递

### 4.1 runner.sh init 接收的环境变量

框架传递两类环境变量给 runner.sh：

**内置变量（框架自动生成）：**
| 变量名 | 说明 |
|--------|------|
| `RUN_ID` | init_YYYYMMDD_HHMMSS |
| `AGENT_ID` | 用户指定的 agent_id |
| `WORKSPACE_DIR` | Workspace 根目录 |
| `TASK_DIR` | Task 目录（相对路径） |
| `RUN_DIR` | 临时执行目录 |
| `MSG_FILE` | 空文件（init 不需要消息） |
| `TIMEOUT_SECS` | 从模板继承 |

**custom_env_vars（用户指定 + 模板默认）：**
| 变量名 | 来源 |
|--------|------|
| `CDP_ENDPOINT` | 用户 env_vars 或模板默认 |
| `DEFAULT_MODEL` | 用户 env_vars 或模板默认 |

### 4.2 runner.sh init 返回的环境变量

runner.sh 写入 `$OUTPUT_DIR/custom_env_vars.sh`：

```bash
# custom_env_vars.sh - runner.sh init 输出的环境变量
SESSION_ID="8d5306c4-2218-450c-baa8-b05bcebffcf5"
# 其他需要持久化的变量...
```

框架解析后：
- 读取所有 KEY=VALUE 变量
- 合并到 `{agent_id}.yaml` 的 `custom_env_vars`
- 如果有同名参数，init 返回值优先（覆盖用户初始设置）

## 5. 状态流转

```
创建时：
  uninitialized → runner.sh init → initialized

后续执行（send）：
  initialized → runner.sh send → ready

失败情况：
  uninitialized → runner.sh init (失败) → init_failed
```

| 状态 | 说明 |
|------|------|
| `uninitialized` | 创建后未执行 init（旧状态，create 时会自动 init） |
| `initialized` | init 成功，SESSION_ID 已获取 |
| `init_failed` | init 失败，需要检查 runner.sh |
| `ready` | 已执行过 send，可以继续使用 |

## 6. 错误诊断

init 失败时，框架保留临时目录，包含：

```
$TASK_DIR/.at/external_agents/{agent_id}_init_tmp/
├── init_stdout.txt     # runner.sh 输出
├── init_stderr.txt     # runner.sh 错误
├── SUMMARY.txt         # 结果摘要（如有）
└── debug.log           # 调试日志（runner.sh 写入）
```

**常见错误：**

| 错误 | 原因 | 解决方案 |
|------|------|----------|
| `runner.sh not found` | runner_path 配置错误 | 检查 registry.yaml 中 runner_path |
| `Missing required env_var` | 必填变量未设置 | 在 env_vars 中提供该变量 |
| `INIT_RESULT_JSON not found` | runner.sh 未写入结果 | 检查 runner.sh 是否正确输出 |
| `CDP 连接失败` | Chrome 未启动或端口错误 | 启动 Chrome 远程调试模式 |

## 7. 调用示例

**阿排调用工具创建实例：**

```
external_agent action=create template_id=opl_chat agent_id=opl_reviewer env_vars={"DEFAULT_MODEL": "gpt-5.5", "CDP_ENDPOINT": "http://localhost:9223"}
```

**返回结果（成功）：**

```json
{
  "agent_id": "opl_reviewer",
  "template_id": "opl_chat",
  "status": "initialized",
  "init_result": {"session_id": "8d5306c4-2218-450c-baa8-b05bcebffcf5"},
  "summary": "实例已创建并初始化，可通过 @opl_reviewer 或 call_agent 调用"
}
```

**返回结果（失败）：**

```json
{
  "agent_id": "opl_reviewer",
  "template_id": "opl_chat",
  "status": "init_failed",
  "exit_error": "runner.sh init 执行失败",
  "stdout": "...",
  "stderr": "...",
  "debug_log": "...",
  "summary": "runner.sh init 执行失败。请检查 stdout/stderr/debug_log 了解详情。"
}
```

## 8. 后续调用

创建成功后，可通过以下方式使用：

1. **@引用**：在消息中使用 `@opl_reviewer 你的问题`
2. **call_agent 工具**：阿排调用 `call_agent agent_id=opl_reviewer prompt="你的问题"`
3. **WebSocket API**：前端调用 `runs.start` API

每次 send 执行时：
- 框架从 `{agent_id}.yaml` 读取 `custom_env_vars.SESSION_ID`
- 写入 `env.sh` 传递给 runner.sh
- runner.sh 使用 SESSION_ID 打开已有会话
