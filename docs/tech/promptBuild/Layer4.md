# Layer4 - Task Context

## 概述

Layer 4 提供任务的上下文信息，包括：
- **SKILLS**：当前任务可用的技能集合
- **TASK.md**：根目录和子目录的任务定义文件

这一层告诉 Agent：**要做什么、有什么能力、如何完成**。

---

## 数据来源

| 数据 | 来源 | 说明 |
|------|------|------|
| Skills | `self.skills` Map | 与当前任务绑定的技能定义 |
| Root TASK.md | `self.task_definition` | 根目录下的任务定义 |
| Subdir TASK.md | `self.subdir_task_mds` | 子目录下的任务定义（可多个） |

---

## 输出格式

```markdown
# Task Context

## Skill: skill-id

[Skill 的完整 Markdown 内容，不含 frontmatter]

---

## Task Context: dir-name

[子目录 TASK.md 的内容，不含 frontmatter]

---

## Task Overview

[根目录 TASK.md 的内容，不含 frontmatter]
```

---

## build_task_context_layer() 实现

```rust
/// Build Task Context Layer: Skills + Subdirectory TASK.md + Root TASK.md.
pub fn build_task_context_layer(&self) -> Option<String> {
    if self.skills.is_empty() 
       && self.task_definition.is_none() 
       && self.subdir_task_mds.is_empty() {
        return None;
    }

    let mut parts = Vec::new();

    // 1. Skills
    if !self.skills.is_empty() {
        let skills_section = self.skills.iter()
            .map(|(id, content)| {
                let clean_content = self.remove_frontmatter(content);
                format!("## Skill: {}\n\n{}", id, clean_content)
            })
            .collect::<Vec<_>>()
            .join("\n\n---\n\n");
        parts.push(skills_section);
    }

    // 2. Subdirectory TASK.md
    if !self.subdir_task_mds.is_empty() {
        for (path, content) in &self.subdir_task_mds {
            let clean_content = self.remove_frontmatter(content);
            let title = if path.is_empty() {
                "Task Context (Root)".to_string()
            } else {
                let dir_name = path.replace("/TASK.md", "");
                format!("Task Context: {}", dir_name)
            };
            parts.push(format!("## {}\n\n{}", title, clean_content));
        }
    }

    // 3. Root TASK.md
    if let Some(ref task_def) = self.task_definition {
        let clean_content = self.remove_frontmatter(task_def);
        if self.subdir_task_mds.is_empty() {
            parts.push(format!("## Task Definition\n\n{}", clean_content));
        } else {
            parts.push(format!("## Task Overview\n\n{}", clean_content));
        }
    }

    Some(parts.join("\n\n---\n\n"))
}
```

---

## 处理逻辑

### FrontMatter 移除

所有 SKILL 和 TASK.md 文件可能包含 YAML frontmatter，需要在展示前移除：

```rust
fn remove_frontmatter(&self, content: &str) -> String {
    if !content.starts_with("---\n") {
        return content.to_string();
    }
    if let Some(end_idx) = content[4..].find("\n---\n") {
        let actual_end = end_idx + 4 + 5;
        return content[actual_end..].to_string();
    }
    content.to_string()
}
```

---

## 与 Layer 1 的关系

| Layer | 内容 | 作用域 | 说明 |
|-------|------|--------|------|
| Layer 1 | AGENTS.md + TOOLS.md | **全局** | 智能体是谁、有什么工具 |
| Layer 4 | SKILLS + TASK.md | **任务级** | 当前任务要做什么、用什么策略 |

**核心区别：**
- Layer 1 回答："我是谁？我有什么能力？"
- Layer 4 回答："这次要做什么？怎么用这些能力？"

---

## Task Context vs Task Definition

| 术语 | 含义 | 位置 |
|------|------|------|
| **Task Definition** | 根目录 TASK.md | `task_root/TASK.md` |
| **Task Context** | 子目录 TASK.md 集合 | `task_root/subdir/TASK.md` (多个) |

当存在子目录 TASK.md 时，根目录的标题变为 "Task Overview"，否则为 "Task Definition"。

---

## Token 占比

Layer 4 通常占总 token 的 **10-30%**，取决于：
- Skills 的数量和复杂度
- TASK.md 的详细程度
- 子目录 TASK.md 的数量

---

## 示例场景

### 场景 1：简单任务（只有根 TASK.md）

```markdown
# Task Context

## Task Definition

# 技术文档同步更新任务

## 🎯 目标

同步更新 ./tech 目录下的所有 Markdown 技术文档...
```

### 场景 2：复杂任务（有多个 Skills 和子目录 TASK.md）

```markdown
# Task Context

## Skill: doc-generator

使用 Rust 生成技术文档的技能...

---

## Task Context: api

API 文档的编写规范...

---

## Task Context: backend

后端架构的文档要求...

---

## Task Overview

整体任务的目标和交付物...
```

---

## 注意事项

1. **顺序固定**：Skills → Subdir TASK.md → Root TASK.md
2. **FrontMatter 必须移除**：避免重复的 YAML 头部
3. **分隔符清晰**：每个部分用 `---` 分隔
4. **可为空**：如果没有任何数据，返回 `None` 不生成此 Layer

---

## 与 7-Layer 架构的对应关系

```text
Layer 1: Identity           → AGENTS.md + TOOLS.md
Layer 2: History Summary    → 历史摘要
Layer 3: Recent History     → 最近对话
┌─────────────────────────────────────┐
│ Layer 4: Task Context      → SKILLS + TASK.md │ ← 本层
└─────────────────────────────────────┘
Layer 5: Environment        → UI 状态 + 工作目录
Layer 6: Working Set        → 打开的文件内容
Layer 7: User Question      → 用户消息
```

**本质**：Layer 4 是将 **Task.md 作为 Agent 协作契约** 的技术实现——意图写清楚，成果放到位。
