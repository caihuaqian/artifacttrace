# Workspace.md - Workspace 目录结构

## 概述

Workspace 是 ArtifactTrace 的根目录，包含所有 Task、Agent、Template、Skills 等数据。采用文件-first 设计，所有数据以文件形式存储。

---

## 目录结构

```
workspace/
├── .at/
│   ├── settings.json        ← 全局设置
│   ├── blobs/               ← 文件历史版本快照（按 Task 分）
│   └── index.db             ← Artifact Indexer 数据库
│
├── tasks/
│   └── MM-DD-task-name/     ← Task 目录
│       ├── task.yaml        ← Task 元数据
│       ├── TASK.md          ← Task 定义（用户可见）
│       ├── inputs/          ← 输入文件
│       ├── outputs/         ← 输出文件
│       ├── artifacts.yaml   ← Artifact 标记列表
│       └── .at/
│           ├── run/
│           │   └── run_XXX/ ← Run 目录
│           │       ├── run.yaml
│           │       ├── trace.jsonl
│           │       ├── steps/
│           │       └── calls/
│           └── blobs/       ← 文件版本快照
│
├── agents/
│   └── {agentId}/           ← Agent 目录
│       ├── agent.yaml       ← Agent 配置
│       ├── AGENTS.md        ← Agent 提示模板
│       ├── TOOLS.md         ← 工具使用指南
│       └── run/
│           └── run_XXX/     ← Agent 独立 Run 目录
│               ├── run.yaml
│               └── trace.jsonl
│
├── templates/
│   └── tasks/               ← Task 模板目录
│       └── {templateId}/
│           ├── TASK.md
│           └── template.yaml
│
├── skills/
│   └── {skillId}/           ← Skill 目录
│       ├── SKILL.md         ← Skill 定义
│       └── skill.yaml       ← Skill 配置
│
├── docs/                    ← 用户指南和技术文档
│   └── user-guide/          ← 用户使用指南
│       ├── quick-start_zh.md
│       ├── quick-start_en.md
│       ├── agents_zh.md
│       └── images/          ← 配图资源
│
└── archived/                ← 已归档的 Task
```

---

## docs/ 目录说明

`docs/` 目录存放**用户指南和技术文档**，供前端展示和 API 访问：

| 子目录 | 说明 |
|--------|------|
| `user-guide/` | 用户使用指南（多语言版本） |
| `user-guide/images/` | 指南中的配图资源 |

### 文档命名规范

采用 `{name}_{lang}.md` 格式：
- `quick-start_zh.md` - 快速开始（中文版）
- `quick-start_en.md` - 快速开始（英文版）
- `agents_zh.md` - 智能体使用指南（中文版）

### API 访问方式

```http
GET /api/docs/user-guide?name=quick-start&lang=zh
Content-Type: text/markdown; charset=utf-8
```

**源码位置**：`crates/api/src/http/docs.rs` :: `get_user_guide()`

---

## Task 目录详解

### task.yaml

```yaml
id: "04-17-mytask"
title: "分析代码项目"
status: "in_progress"        # pending | in_progress | completed
created_at: "2026-04-17T10:00:00Z"
updated_at: "2026-04-17T12:00:00Z"
marked_status: "in_progress" # completed | in_progress | null
total_input_tokens: 5000
total_output_tokens: 2000
```

### TASK.md

```markdown
---
status: in_progress
created_at: 2026-04-17
priority: high
agent: 小蜗牛
---

## 任务目标

分析代码项目的结构，生成项目文档。

## 待办事项

- [ ] 分析目录结构
- [ ] 读取关键文件
- [x] 生成初步文档
- [ ] 完善 API 文档

## 执行日志

| 时间 | 动作 | 执行者 | 结果 | 关联 Run |
|------|------|--------|------|----------|
| 10:00 | 开始分析 | 小蜗牛 | 成功 | run_001 |

## Artifacts

| 产物名称 | 类型 | 路径 | 创建时间 |
|----------|------|------|----------|
| API文档 | markdown | outputs/api.md | 10:30 |
```

---

## Run 目录详解

### run.yaml

```yaml
id: "run_20260417_xxx"
task_id: "04-17-mytask"
agent_id: "小蜗牛"
status: "completed"
started_at: "2026-04-17T10:00:00Z"
completed_at: "2026-04-17T10:30:00Z"
input_tokens: 500
output_tokens: 200
versions:
  - path: outputs/api.md
    blob_id: abc123
    type: run_complete
```

### trace.jsonl

```jsonl
{"event_type":"run_started",...}
{"event_type":"model_call_started",...}
{"event_type":"tool_call_started",...}
{"event_type":"run_completed",...}
```

---

## Agent 目录详解

### agent.yaml

```yaml
id: "小蜗牛"
name: "小蜗牛"
description: "通用编程助手"
avatar: "🐌"
default_model: "openai-gpt-4"
tool_permissions:
  mode: "whitelist"
  allowed: ["read_file", "write_file", "search_file", "call_agent"]
  denied: ["delete_file", "run_shell"]
variables:
  DEFAULT_TIMEOUT: 60
metadata:
  version: "1.0"
  created_at: "2026-01-01"
```

### AGENTS.md

```markdown
# Agent 行为指南

## 基本原则

1. 先分析，再行动
2. 保持代码风格一致
3. 及时报告进度

## 文件操作规范

- 读取前先检查文件类型
- 写入前确认目标路径
- 使用 apply_patch 进行精确修改
```

### TOOLS.md

```markdown
# 工具使用指南

## read_file

用于读取文件内容。参数：path（必填）

## write_file

用于写入文件内容。参数：path, content

## call_agent

委托任务给其他 Agent。参数：agent_id, prompt
```

---

## .at/ 目录说明

`.at/` 目录存储运行时数据和元信息：

| 子目录/文件 | 说明 |
|------------|------|
| `settings.json` | 全局设置（API keys, MCP servers, 等） |
| `blobs/` | 文件历史版本快照（按 Task 分） |
| `index.db` | Artifact Indexer 数据库（SQLite） |
| `run/` | Run 数据（按 Task 分） |

### settings.json

```json
{
  "api_keys": {
    "openai": "sk-xxx"
  },
  "default_model": "openai-gpt-4",
  "max_agent_depth": 5,
  "mcp_servers": {
    "playwright": {
      "transport": "stdio",
      "command": "npx",
      "args": ["-y", "@anthropic-ai/mcp-server-playwright"]
    }
  },
  "file_watcher": {
    "enabled": true
  }
}
```

---

## Path Resolver

ArtifactTrace 使用路径前缀解决路径：

| 前缀 | 解析规则 |
|------|----------|
| `workspace://` | Workspace 根目录 |
| `task://` | 当前 Task 目录 |
| `run://` | 当前 Run 目录 |
| `artifact://{type}/` | Artifact 类型目录 |
| `ref://{task_id}/` | 引用其他 Task |

### 解析示例

```rust
pub fn resolve_path(prefix: &str, path: &str, ctx: &RunnerContext) -> PathBuf {
    match prefix {
        "workspace://" => ctx.workspace_root.join(path),
        "task://" => ctx.task_dir.unwrap().join(path),
        "run://" => ctx.run_dir.join(path),
        "artifact://output/" => ctx.task_dir.unwrap().join("outputs").join(path),
        _ => PathBuf::from(path),
    }
}
```

---

## Task 命名规则

Task 目录名遵循 `MM-DD-task-name` 格式：

- `MM-DD`: 创建日期（月-日）
- `task-name`: 任务名称（kebab-case）

示例：
- `04-17-code-analysis`
- `03-27-refactor-module`
- `01-15-init-project`

---

## 文件监听排除

FileWatcher 排除以下目录：
- `.at/` 目录（运行时数据）
- `agents/{agentId}/run/` 目录（Agent Run 历史）
- `templates/tasks/` 目录（Template 配置）
- `skills/` 目录（Skill 配置）

这些目录的变更不触发 `file_changed` 事件。