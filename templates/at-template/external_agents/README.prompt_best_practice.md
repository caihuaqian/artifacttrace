# Prompt 构建最佳实践

本文档指导外部智能体 runner.sh 如何正确使用 env.sh 中的环境变量和 `$INPUT_DIR` 中的文件，构建有效的 prompt。

---

## 1. 七层架构概览

Prompt 构建采用 7 层架构，每层回答一个核心问题：

| 层次 | 核心问题 | 环境变量/文件 | 优先级 |
|------|----------|---------------|--------|
| Layer 1 | 你是谁 | `AGENT_ID`, `AGENT_TEMPLATE_ID` | 最高 |
| Layer 2 | 过去发生了什么 | `HISTORY_SUMMARY_FILE` | 高 |
| Layer 3 | 刚才做了什么 | `RECENT_CONVERSATION_FILE` | 高 |
| Layer 4 | 这次要做什么 | `TASK_FILE`, `SKILLS_FILE`, `INJECTION_PLAN_FILE` | 中 |
| Layer 5 | 在哪做 | `WORKSPACE_DIR`, `CWD` | 中 |
| Layer 6 | 正在编辑什么 | `INJECTION_PLAN_FILE` 中的文件 | 低 |
| Layer 7 | 现在想要什么 | `MSG_FILE`, `SELECTED_CONTENT_FILE` | 最高 |

**优先级原则：**
- Layer 7（用户请求）是核心，必须完整传递
- Layer 6（当前文件）优先于 Layer 3（历史对话）
- Layer 1（身份）影响智能体行为模式

### 1.1 SELECTED_CONTENT_FILE 重要说明

`SELECTED_CONTENT_FILE` 是 Layer 7 中**用户手动选中**的某一个文件里的某一部分内容，具有特殊重要性：

**特点：**
- 用户主动选择，代表用户当前关注的焦点
- 内容不会很长（通常几十到几百行）
- 是上下文中最关键的信息

**使用原则：**
- **必须 inline 到提示词**：直接嵌入到发送给智能体的消息中
- **永远不要 upload**：即使智能体支持文件上传，选中内容也要 inline
- **优先级最高**：在构建 prompt 时，selected content 应放在显眼位置

**最佳实践：**
```bash
# Layer 7: 用户请求（核心）
local prompt=$(cat "$MSG_FILE")

# Layer 7: 选中内容（最高优先级，必须 inline）
local selected=""
if [[ -f "$SELECTED_CONTENT_FILE" ]] && [[ -s "$SELECTED_CONTENT_FILE" ]]; then
  selected="\n\n【用户选中内容 - 重要！】\n$(cat "$SELECTED_CONTENT_FILE")"
fi

# 先放选中内容，再放注入文件
local full_prompt="$prompt$selected$injected_files$task_context"
```

**为什么不能 upload：**
1. 选中内容是片段，不是完整文件，upload 可能造成困惑
2. 用户特意选中，说明需要智能体立即关注这部分
3. inline 让智能体直接看到内容，无需额外操作

---

## 2. init 命令使用指南

### 2.1 目标

初始化会话，一次性传递完整上下文，让目标智能体了解：
- 它在参与一个多智能体框架的协作
- 它的昵称是什么
- 其他智能体（如 @阿排）是什么角色
- 当前任务背景、工作环境、历史信息

**设计原则：init 传入所有可用信息，避免额外的 update-context 步骤。**

### 2.2 关键层级

| 层级 | 使用方式 | 必需性 |
|------|----------|--------|
| Layer 1 | 身份信息 + 多智能体协作说明 | ✅ 必需 |
| Layer 2 | 历史摘要（如有） | ⚪ 有则传递 |
| Layer 3 | 最近对话（如有） | ⚪ 有则传递 |
| Layer 4 | 任务背景 | ✅ 推荐 |
| Layer 5 | 工作目录信息 | ✅ 必需 |
| Layer 6 | 注入文件（如有） | ⚪ 有则传递 |
| Layer 7 | 初始化消息 | ✅ 必需 |

### 2.3 最佳实践

```bash
cmd_init() {
  # Layer 1: 身份信息（告诉目标智能体它的角色和多智能体协作背景）
  local identity="你的昵称是 $AGENT_ID（模板: $AGENT_TEMPLATE_ID）。

你正在参与一个多智能体框架（ArtifactTrace）的协作任务。
在这个框架中：
- @阿排 是内置的主智能体，负责任务规划、工具调用和结果汇总
- @其他外部智能体（如你）是被调用的专业助手，负责特定领域的任务
- 当阿排需要你的专业能力时，会通过 @你的昵称 调用你
- 你的回复会被阿排整合到整体任务流程中"

  # 根据智能体类型补充说明
  if [[ "$AGENT_TYPE" == "web" ]]; then
    identity+="\n\n注意：你是 Web 智能体，无法直接访问本地文件系统。
框架会通过以下方式同步本地文件给你：
- 上传文件：对于需要完整查看的文件，框架会自动上传
- 提示词同步：部分文件内容会直接嵌入到发送给你的消息中
你可以要求查看特定文件，阿排会帮你获取并传递"
  elif [[ "$AGENT_TYPE" == "cli" ]]; then
    identity+="\n\n注意：你是 CLI 智能体，可以直接访问本地文件系统。
工作目录: $CWD
你可以使用文件路径直接读取或编辑文件"
  fi

  # Layer 2: 历史摘要（如有）
  local history_summary=""
  if [[ -f "$HISTORY_SUMMARY_FILE" ]]; then
    history_summary="\n【历史摘要】\n$(cat "$HISTORY_SUMMARY_FILE")"
  fi

  # Layer 3: 最近对话（如有）
  local recent_conv=""
  if [[ -f "$RECENT_CONVERSATION_FILE" ]]; then
    recent_conv="\n【最近对话】\n$(cat "$RECENT_CONVERSATION_FILE")"
  fi

  # Layer 4: 任务背景
  local task_context=""
  if [[ -f "$TASK_FILE" ]]; then
    task_context="\n【任务背景】\n$(cat "$TASK_FILE")"
  fi
  if [[ -f "$SKILLS_FILE" ]]; then
    task_context+="\n【技能摘要】\n$(cat "$SKILLS_FILE")"
  fi

  # Layer 5: 工作环境
  local environment="当前工作目录: $CWD
Workspace 根目录: $WORKSPACE_DIR"

  # Layer 6: 注入文件（如有）
  local injected_files=""
  if [[ -f "$INJECTION_PLAN_FILE" ]]; then
    injected_files=$(load_injection_plan_files)
  fi

  # Layer 7: 初始化消息
  local init_msg="Session initialized. Ready for tasks."
  
  # 构建完整 prompt：按 Layer 1-7 顺序拼接
  local full_prompt="$identity\n\n$history_summary\n\n$recent_conv\n\n$task_context\n\n$environment\n\n$injected_files\n\n$init_msg"
  
  # 发送给目标智能体...
}
```

### 2.4 多智能体协作说明要点

告知目标智能体：
1. **框架背景**：正在参与多智能体协作框架 ArtifactTrace
2. **角色定位**：它是被调用的专业助手
3. **主智能体**：@阿排 是内置主智能体，负责规划和协调
4. **调用机制**：通过 @昵称 被调用，回复会被整合
5. **交互方式**：用户可能直接 @它，也可能通过阿排间接调用

### 2.5 Web Agent vs CLI Agent 身份差异

| 类型 | 文件访问说明 | 身份信息补充 |
|------|--------------|--------------|
| **Web Agent** | 无法直接访问本地文件，通过上传/提示词同步 | 必须告知文件获取方式 |
| **CLI Agent** | 可直接访问本地文件系统 | 告知工作目录即可 |

**Web Agent 身份示例：**
```
你是 Web 智能体，无法直接访问本地文件系统。
框架会通过以下方式同步本地文件给你：
- 上传文件：对于需要完整查看的文件，框架会自动上传
- 提示词同步：部分文件内容会直接嵌入到发送给你的消息中
```

**CLI Agent 身份示例：**
```
你是 CLI 智能体，可以直接访问本地文件系统。
工作目录: /path/to/workspace
你可以使用文件路径直接读取或编辑文件。
```

### 2.6 init 设计原则

**一次性传递所有可用上下文，避免额外的 update-context 步骤。**

| 层级 | 传递策略 |
|------|----------|
| Layer 1 | ✅ 必传 |
| Layer 2 | ⚪ 有 history_summary 则传 |
| Layer 3 | ⚪ 有 recent_conversation 则传 |
| Layer 4 | ✅ 有则传 |
| Layer 5 | ✅ 必传 |
| Layer 6 | ⚪ 有 injection_plan 则传 |
| Layer 7 | ✅ 必传（初始化消息） |

---

## 3. send 命令使用指南

### 3.1 目标

发送用户请求，传递当前任务上下文和注入文件，让智能体理解"现在做什么"。

**注意：** 外部智能体有自己的 session 历史（如 Kimi 的对话保存在网站上），因此 send 命令**不传递历史信息**。历史摘要和最近对话通过 `update-context` 命令在适时时机同步。

### 3.2 关键层级

| 层级 | 使用方式 | 必需性 | 说明 |
|------|----------|--------|------|
| Layer 4 | 任务上下文 | ✅ 推荐 | TASK.md + SKILLS.md |
| Layer 6 | 注入文件 | ✅ 必需 | 从 injection_plan.json 加载 |
| Layer 7 | 用户请求 | ✅ 必需 | MSG_FILE + SELECTED_CONTENT_FILE |

**send 不使用的层级：**

| 层级 | 原因 |
|------|------|
| Layer 1 | 已在 init 时确立身份 |
| Layer 2 | 历史摘要通过 update-context 同步，不每次 send |
| Layer 3 | 最近对话通过 update-context 同步，不每次 send |
| Layer 5 | 已在 init 时确立工作环境 |

### 3.3 最佳实践

```bash
cmd_send() {
  # Layer 4: 任务上下文（简要）
  local task_context=""
  if [[ -f "$TASK_FILE" ]]; then
    task_context="\n\n【任务背景】\n$(cat "$TASK_FILE")"
  fi
  
  # Layer 6: 注入文件（核心！从 injection_plan.json 加载）
  local injected_files=""
  if [[ -f "$INJECTION_PLAN_FILE" ]]; then
    injected_files=$(load_injection_plan_files)
  fi
  
  # Layer 7: 用户请求（核心）
  local prompt=$(cat "$MSG_FILE")
  
  # Layer 7: 选中内容（如有，最高优先级）
  local selected=""
  if [[ -f "$SELECTED_CONTENT_FILE" ]] && [[ -s "$SELECTED_CONTENT_FILE" ]]; then
    selected="\n\n【用户选中内容】\n$(cat "$SELECTED_CONTENT_FILE")"
  fi
  
  # 构建完整 prompt：按 Layer 4, 6, 7 顺序拼接
  local full_prompt="$task_context$injected_files$prompt$selected"
  
  # 发送给目标智能体...
}
```

### 3.4 injection_plan.json 解析示例

```bash
# 解析 injection_plan.json 并加载文件
load_injection_plan_files() {
  local plan_file="$INJECTION_PLAN_FILE"
  if [[ ! -f "$plan_file" ]]; then
    return ""
  fi
  
  # 使用 Python 解析 JSON
  python3 << PYEOF
import json
import os

plan_path = os.environ.get("INJECTION_PLAN_FILE", "")
cwd = os.environ.get("CWD", "")

with open(plan_path) as f:
    plan = json.load(f)

output_parts = []

# 处理 task_items
for item in plan.get("task_items", []):
    if item.get("inject_mode") == "none":
        continue
    path = item["path"]
    full_path = os.path.join(cwd, path) if not path.startswith("/") else path
    try:
        with open(full_path, "r") as file:
            content = file.read()
            output_parts.append(f"【{path}】\n{content}")
    except:
        pass

# 处理 working_items
for item in plan.get("working_items", []):
    if item.get("inject_mode") == "none":
        continue
    path = item["path"]
    full_path = os.path.join(cwd, path) if not path.startswith("/") else path
    try:
        with open(full_path, "r") as file:
            content = file.read()
            output_parts.append(f"【{path}】\n{content}")
    except:
        pass

# 处理 manual_items
for item in plan.get("manual_items", []):
    path = item["path"]
    full_path = os.path.join(cwd, path) if not path.startswith("/") else path
    try:
        with open(full_path, "r") as file:
            content = file.read()
            output_parts.append(f"【{path} - 手动添加】\n{content}")
    except:
        pass

print("\n\n".join(output_parts))
PYEOF
}
```

---

## 4. update-context 命令使用指南

### 4.1 目标

向已有会话注入上下文更新，让智能体了解最新的任务状态。

### 4.2 关键层级

| 层级 | 使用方式 | 必需性 |
|------|----------|--------|
| Layer 2 | 最新历史摘要 | ⚪ 推荐 |
| Layer 3 | 最近对话 | ⚪ 推荐 |
| Layer 4 | 任务上下文更新 | ✅ 必需 |
| Layer 6 | 新的注入文件 | ⚪ 可选 |

### 4.3 最佳实践

```bash
cmd_update_context() {
  # 构建上下文更新消息
  local update_parts=()
  update_parts+=("【上下文同步】")
  
  # Layer 2: 历史摘要
  if [[ -f "$HISTORY_SUMMARY_FILE" ]]; then
    update_parts+=("\n## 历史摘要\n$(cat "$HISTORY_SUMMARY_FILE")")
  fi
  
  # Layer 3: 最近对话
  if [[ -f "$RECENT_CONVERSATION_FILE" ]]; then
    update_parts+=("\n## 最近对话\n$(cat "$RECENT_CONVERSATION_FILE")")
  fi
  
  # Layer 4: 任务信息
  if [[ -f "$TASK_FILE" ]]; then
    update_parts+=("\n## 任务信息\n$(cat "$TASK_FILE")")
  fi
  
  # Layer 4: 技能摘要
  if [[ -f "$SKILLS_FILE" ]]; then
    update_parts+=("\n## 技能摘要\n$(cat "$SKILLS_FILE")")
  fi
  
  # Layer 6: 注入文件（如有）
  if [[ -f "$INJECTION_PLAN_FILE" ]]; then
    update_parts+=("\n## 相关文件\n$(load_injection_plan_files)")
  fi
  
  # 结束提示
  update_parts+=("\n请根据以上信息更新你的工作上下文。")
  
  # 合并
  local full_update=$(printf '%s\n' "${update_parts[@]}")
  
  # 发送给目标智能体...
}
```

### 4.4 update-context 触发时机

外部智能体的 session 有自己的对话历史，不需要每次 send 都同步。以下时机应触发 update-context：

| 触发时机 | 说明 | 前端入口 |
|----------|------|----------|
| **长时间未交互后恢复** | session 可能遗忘上下文，需重新同步 | AgentStatusBar 菜单 → "同步上下文" |
| **任务状态重大变化** | TASK.md 更新、任务完成、新任务开始 | 阿排自动触发 |
| **相关文件列表变化** | 需要让智能体了解新的相关文件 | 用户手动触发 |
| **跨 Task 调用** | 同一 session 被用于不同 Task | 阿排跨 Task 调用时自动触发 |
| **阿排执行关键步骤后** | 阿排完成重要工具调用，需告知外部智能体 | 阿排自动触发 |

**建议策略：**
- 不要每次 send 都同步历史（避免重复、浪费 token）
- 阿排完成关键决策后主动同步
- 用户可通过 UI 手动触发

---

## 5. injection_plan.json 使用详解

### 5.1 数据结构

```json
{
  "task_items": [
    {
      "path": "TASK.md",
      "inject_mode": "full | excerpt | none",
      "reason": "任务核心文件",
      "estimated_tokens": 640,
      "excerpt_strategy": "head_tail | null",
      "score": 3
    }
  ],
  "working_items": [...],
  "manual_items": [...],
  "removed_items": [...],
  "excluded_items": [...],
  "total_estimated_tokens": 1090,
  "summary": "约 1.1K tokens"
}
```

### 5.2 inject_mode 处理策略

| Mode | 处理方式 | 说明 |
|------|----------|------|
| `full` | 读取完整文件内容 | 文件较小，可完整注入 |
| `excerpt` | 读取文件头尾部分 | 文件较大，需裁剪 |
| `none` | 不注入 | 用户明确排除 |

### 5.3 excerpt 策略实现

```bash
# excerpt 处理：取文件头尾
get_excerpt_content() {
  local file_path="$1"
  local strategy="$2"  # head_tail
  local max_lines=50   # 每段最大行数
  
  if [[ "$strategy" == "head_tail" ]]; then
    local head=$(head -n $max_lines "$file_path")
    local tail=$(tail -n $max_lines "$file_path")
    echo "$head\n\n... [中间内容已省略] ...\n\n$tail"
  fi
}
```

### 5.4 文件路径解析

injection_plan.json 中的 `path` 是相对路径，需要结合 `CWD` 或 `TASK_DIR` 解析：

```bash
resolve_file_path() {
  local relative_path="$1"
  local cwd="${CWD:-$TASK_DIR}"
  
  # 如果已是绝对路径，直接返回
  if [[ "$relative_path" == /* ]]; then
    echo "$relative_path"
  else
    echo "$cwd/$relative_path"
  fi
}
```

---

## 6. Token 预算管理

### 6.1 各层级典型 Token 占用

| 层级 | 占用范围 | 建议 |
|------|----------|------|
| Layer 1 | 50-100 tokens | 简要身份信息 |
| Layer 2 | 200-500 tokens | 压缩后的摘要 |
| Layer 3 | 1000-5000 tokens | 最近 5-10 轮对话 |
| Layer 4 | 500-1500 tokens | TASK.md + SKILLS.md |
| Layer 6 | 1000-3000 tokens | 注入文件内容 |
| Layer 7 | 100-500 tokens | 用户请求 |

### 6.2 injection_plan 的 total_estimated_tokens

`injection_plan.json` 中的 `total_estimated_tokens` 表示 Layer 6 的预估 token 数：

```bash
# 获取预估 token 数
get_estimated_tokens() {
  python3 -c "
import json, os
plan = json.load(open(os.environ['INJECTION_PLAN_FILE']))
print(plan.get('total_estimated_tokens', 0))
"
}
```

**建议：**
- 如果 `total_estimated_tokens > 5000`，考虑警告用户
- 如果 `total_estimated_tokens > 10000`，建议裁剪或移除部分文件

---

## 7. Web Agent 特殊处理

### 7.1 文件上传 vs Inline

对于 Web Agent（如 Kimi、OPL），需要区分处理方式：

| inject_mode | 文件大小 | 处理方式 |
|-------------|----------|----------|
| `full` | < 10KB | inline 到 MSG_FILE |
| `full` | >= 10KB | upload（使用 playwright） |
| `excerpt` | 任意 | inline 片段到 MSG_FILE |

### 7.2 上传文件列表生成

```bash
# 从 injection_plan 生成 UPLOAD_FILES 环境变量
generate_upload_files() {
  python3 << PYEOF
import json
import os

plan_path = os.environ.get("INJECTION_PLAN_FILE", "")
cwd = os.environ.get("CWD", "")

with open(plan_path) as f:
    plan = json.load(f)

upload_files = []

# 收集 full 模式的大文件
for item in plan.get("working_items", []) + plan.get("manual_items", []):
    if item.get("inject_mode") == "full":
        # 检查文件大小
        path = item["path"]
        full_path = os.path.join(cwd, path) if not path.startswith("/") else path
        try:
            size = os.path.getsize(full_path)
            if size > 10240:  # > 10KB
                upload_files.append(full_path)
        except:
            pass

print(";".join(upload_files))
PYEOF
}
```

---

## 8. CLI Agent 特殊处理

### 8.1 Path Only 策略

对于 CLI Agent（如 claude_code_local），可以直接传递文件路径：

```bash
# CLI Agent 通常在 WORKSPACE_DIR 中执行，可直接读取文件
# 因此可以只传递路径，不传递内容
build_path_list() {
  python3 << PYEOF
import json
import os

plan_path = os.environ.get("INJECTION_PLAN_FILE", "")
cwd = os.environ.get("CWD", "")

with open(plan_path) as f:
    plan = json.load(f)

paths = []
for item in plan.get("working_items", []) + plan.get("manual_items", []):
    if item.get("inject_mode") != "none":
        paths.append(item["path"])

print("\n".join(paths))
PYEOF
}
```

---

## 9. 最佳实践总结

### 9.1 init 命令（全量初始化）

```
Layer 1 (身份) + Layer 2 (历史) + Layer 3 (对话) + Layer 4 (任务) + Layer 5 (环境) + Layer 6 (注入文件) + Layer 7 (初始化消息)
```

**设计原则：一次性传递所有可用上下文，避免额外的 update-context 步骤。**

### 9.2 send 命令（聚焦当前）

```
Layer 4 (任务上下文) + Layer 6 (注入文件) + Layer 7 (用户请求)
```

**注意：send 不传递 Layer 2/3（历史信息），这些通过 update-context 适时同步。**

### 9.3 update-context 命令（同步变化）

```
Layer 2 (历史摘要) + Layer 3 (最近对话) + Layer 4 (任务更新) + Layer 6 (新的注入文件，可选)
```

**触发时机：**
- 长时间未交互后恢复
- 任务状态重大变化（TASK.md 更新）
- 跨 Task 调用同一 session
- 阿排完成关键步骤后

### 9.4 核心原则

1. **init 全量初始化**：一次性传递所有可用上下文
2. **send 聚焦当前**：用户请求 + 注入文件 + 简要任务背景
3. **update-context 同步变化**：历史信息 + 任务更新
4. **Web Agent 上传文件**：大文件通过 playwright upload，小文件 inline
5. **CLI Agent 传路径**：文件路径嵌入提示词，智能体自行读取

---

## 10. 相关文档

- [README.runtime.md](README.runtime.md) - 环境变量详细说明
- [README.runner_interface.md](README.runner_interface.md) - runner.sh 接口规范
- [promptBuild/overview.md](../../../../docs/tech/promptBuild/overview.md) - 7 层架构详细设计
- [TODO.inject_plan.md](../../../../docs/externalagent/TODO.inject_plan.md) - injection_plan 设计文档