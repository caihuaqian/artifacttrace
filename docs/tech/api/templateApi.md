# templateApi.md - Template API

## 概述

Template API 提供任务模板和 Skills 的管理功能。通过 WebSocket 调用。

---

## API 列表

| API | 说明 |
|-----|------|
| `templates.list` | 获取任务模板列表 |
| `templates.get` | 获取单个模板 |
| `skills.list` | 获取 Skills 列表 |
| `skills.get` | 获取单个 Skill |

---

## templates.list

获取所有任务模板列表。

### 请求

```json
{
  "type": "templates.list",
  "payload": {}
}
```

### 响应

```json
{
  "type": "templates.list",
  "payload": {
    "templates": [
      {
        "id": "code-analysis",
        "name": "代码分析模板",
        "description": "分析代码项目结构",
        "created_at": "2026-01-01"
      }
    ]
  }
}
```

---

## templates.get

获取单个模板详情。

### 请求

```json
{
  "type": "templates.get",
  "payload": {
    "template_id": "code-analysis"
  }
}
```

### 响应

```json
{
  "type": "templates.get",
  "payload": {
    "template": {
      "id": "code-analysis",
      "name": "代码分析模板",
      "description": "分析代码项目结构",
      "task_content": "## 任务目标\n\n分析代码项目...",
      "default_agent": "小蜗牛",
      "default_files": ["inputs/"]
    }
  }
}
```

---

## skills.list

获取所有 Skills 列表。

### 请求

```json
{
  "type": "skills.list",
  "payload": {}
}
```

### 响应

```json
{
  "type": "skills.list",
  "payload": {
    "skills": [
      {
        "id": "git-commit",
        "name": "Git Commit",
        "description": "提交 Git 变更"
      }
    ]
  }
}
```

---

## skills.get

获取单个 Skill 详情。

### 请求

```json
{
  "type": "skills.get",
  "payload": {
    "skill_id": "git-commit"
  }
}
```

### 响应

```json
{
  "type": "skills.get",
  "payload": {
    "skill": {
      "id": "git-commit",
      "name": "Git Commit",
      "description": "提交 Git 变更",
      "skill_content": "## Skill 定义\n\n执行 git commit...",
      "tools": ["run_shell", "read_file"]
    }
  }
}
```

---

## 模板目录结构

```
templates/
└── tasks/
    └── {templateId}/
        ├── TASK.md        # 模板内容
        └── template.yaml  # 模板配置
```

### template.yaml

```yaml
id: "code-analysis"
name: "代码分析模板"
description: "分析代码项目结构"
default_agent: "小蜗牛"
default_files:
  - "inputs/"
created_at: "2026-01-01"
```

---

## Skills 目录结构

```
skills/
└── {skillId}/
    ├── SKILL.md        # Skill 定义
    └── skill.yaml      # Skill 配置
```

### skill.yaml

```yaml
id: "git-commit"
name: "Git Commit"
description: "提交 Git 变更"
tools:
  - "run_shell"
  - "read_file"
created_at: "2026-01-01"
```

---

## 模板使用

创建任务时指定模板：

```typescript
const newTask = await tasksCreate("新任务", "code-analysis");
```

模板会：
- 复制 TASK.md 内容到新任务
- 使用 default_agent 作为默认 Agent
- 创建 default_files 目录结构

---

## 注意事项

1. **模板 ID**：唯一标识，用于创建任务时引用
2. **Skills 工具权限**：Skills 需要特定工具权限
3. **模板复制**：创建任务时复制模板内容
4. **模板更新**：模板更新不影响已创建的任务