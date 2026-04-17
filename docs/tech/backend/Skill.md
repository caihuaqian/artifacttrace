# Skill.md - Skill 管理机制

## 概述

Skill 是 Agent 可复用的能力单元，通过 SKILL.md 文件定义。Skill 可被多个 Task 共享，也可被 Task 覆盖定制。

---

## 设计原则

1. **文件优先**: 所有 Skill 定义存储在 Markdown 文件中，无需数据库
2. **全局共享**: `workspace/skills/` 存放全局 Skill，所有 Task 可访问
3. **Task 覆盖**: Task 目录下的 `skills/` 可覆盖全局 Skill（使用软链接）
4. **按需注入**: 只有 TASK.md 中声明的 Skill 才会被注入到 Prompt

---

## 目录结构

```text
workspace/
├── skills/                      # 全局 Skill 库
│   ├── spec-writing/
│   │   └── SKILL.md             # Skill 定义文件
│   ├── analysis/
│   │   └── SKILL.md
│   └── playwright-testing/
│   │   └── SKILL.md
│
├── tasks/
│   └── 03-27-demo/
│       ├── TASK.md              # 声明需要的 Skills
│       └── skills/              # Task 级别 Skill（软链接）
│           ├── spec-writing -> ../../skills/spec-writing
│           ├── custom-skill/
│           │   └── SKILL.md     # Task 定制的 Skill
│
└── agents/
    └── 小蜗牛/
        └── skills/              # Agent 级别 Skill（可选）
```

---

## SKILL.md 格式

```markdown
---
name: 规格编写
description: 根据需求文档编写技术规格文档
license: MIT
compatibility: Node.js >= 18
allowed-tools: read_file write_file list_files
metadata:
  author: 小蜗牛团队
  version: 1.0
---

# 规格编写 Skill

## 核心流程

1. 分析需求文档，提取关键功能点
2. 设计技术架构，确定模块划分
3. 编写规格文档，包含 API 定义、数据模型、流程图

## 输出格式

规格文档应包含以下章节：

- **概述**: 功能简介
- **架构设计**: 模块关系图
- **API 定义**: 接口规范
- **数据模型**: Schema 定义

## 最佳实践

- 使用清晰的命名规范
- 保持文档与代码同步
- ...
```

### 必选字段

| 字段 | 说明 |
|------|------|
| `name` | Skill 名称 |
| `description` | Skill 描述 |

### 可选字段

| 字段 | 说明 |
|------|------|
| `license` | 许可证 |
| `compatibility` | 环境兼容性要求 |
| `allowed-tools` | 预批准的工具列表（空格分隔） |
| `metadata` | 额外元数据（任意 key-value） |

---

## Skill 注入机制

### 1. TASK.md 声明 Skills

在 TASK.md 中使用 `## Skills` 章节声明需要的 Skill：

```markdown
---
status: in_progress
---

# 任务描述

...

## Skills

- spec-writing
- playwright-testing
- custom-skill      # Task 本地 Skill（如果存在于 skills/ 目录）
```

### 2. Skill 加载优先级

当 Run 启动时，按以下顺序查找 Skill：

```text
1. {taskDir}/skills/{skillId}/SKILL.md   # Task 级别覆盖
2. workspace/skills/{skillId}/SKILL.md   # 全局 Skill
```

**优先使用 Task 级别 Skill**，若不存在则使用全局 Skill。

### 3. Skill 注入到 Prompt

Skill 内容被注入到 Layer 4（Task Context）：

```text
Layer 4: Task Context
├── Skills 内容
│   ├── ## Skill: spec-writing
│   │   (SKILL.md 内容，去除 frontmatter)
│   └── ## Skill: playwright-testing
│       (SKILL.md 内容)
├── TASK.md 内容
│   (任务定义)
```

---

## 软链接管理

### 创建 Task Skill 软链接

```bash
# 在 Task 目录下创建 skills 目录
cd workspace/tasks/03-27-demo
mkdir -p skills

# 软链接全局 Skill
ln -s ../../skills/spec-writing skills/spec-writing
ln -s ../../skills/playwright-testing skills/playwright-testing
```

### 软链接的优势

| 方式 | 优势 | 劣势 |
|------|------|------|
| **软链接** | 自动同步更新、节省空间 | 依赖全局 Skill 存在 |
| **复制文件** | 完全独立、可定制 | 需手动同步 |

### Task 本地 Skill

在 `skills/` 目录下创建独立 SKILL.md（非软链接），完全覆盖全局 Skill：

```bash
cd workspace/tasks/03-27-demo/skills
mkdir custom-skill
cat > custom-skill/SKILL.md << 'EOF'
---
name: 定制技能
description: 专用于本任务的定制 Skill
---
# 定制技能内容
EOF
```

---

## Skill Registry

### 内存缓存

`SkillRegistry` 在启动时扫描 `workspace/skills/` 并缓存：

```rust
// crates/api/src/skill_registry.rs
pub struct SkillCache {
    pub skill: Skill,
    pub skill_md_content: Option<String>,
    pub loaded_at: u64,
}
```

### 监听文件变化

`FileWatcher` 监听 `skills/` 目录，自动更新缓存：

```text
skills/{skillId}/SKILL.md 修改 → reload_skill(skillId)
skills/{skillId}/ 目录删除 → remove_skill(skillId)
skills/{skillId}/ 目录创建 → add_skill(skillId)
```

---

## Skill 推断

当 TASK.md 未声明 Skills 时，可从 Prompt 关键词推断：

```rust
// crates/api/src/ws/methods/run/scheduler/parser.rs
pub fn extract_keywords_from_prompt(prompt: &str) -> Vec<String> {
    prompt
        .split_whitespace()
        .filter(|w| w.len() > 3)
        .map(|w| w.to_lowercase())
        .take(10)
        .collect()
}

// crates/api/src/skill_registry.rs
pub fn find_skills_by_keywords(keywords: &[String]) -> Vec<(String, f32)> {
    // 匹配 name, description, skill_id
    // 返回按相关性排序的 skill_id + score
}
```

推断的 Skill 也会被注入到 Prompt（最多 3 个）。

---

## HTTP API

### 列出 Skills

```
GET /api/skills?search={query}
Response: { skills: [{ skill_id, name, description }] }
```

### 获取 Skill 详情

```
GET /api/skills/{skillId}
Response: {
    skill_id, name, description,
    license, compatibility, metadata, allowed_tools,
    skill_md_path
}
```

### 推断 Skills

```
POST /api/skills/infer
Body: { description: "...", template_id?: "..." }
Response: {
    preset_skills: [{ skill_id, reason, confidence }],
    inferred_skills: [{ skill_id, reason, confidence }]
}
```

---

## 前端集成

### Template 页面

`Templates.tsx` 展示 Template 和 Skill 关联：

```typescript
interface TaskTemplate {
    template_id: string;
    name: string;
    description: string;
    skills: string[];      // Template 预置 Skills
    ...
}
```

### Task 创建时选择 Skills

创建 Task 时可：
1. 选择 Template（自动关联 Skills）
2. 手动选择 Skills
3. 系统自动推断 Skills

---

## 与 Agent 的关系

### Agent Skill 配置

Agent 可定义默认 Skills：

```yaml
# agents/小蜗牛/agent.yaml
skills:
  - spec-writing
  - analysis
```

### 运行时 Skill 来源

```text
Run 启动时 Skill 来源（合并）：
1. TASK.md ## Skills 章节
2. Agent 默认 Skills
3. Prompt 推断 Skills

优先级：TASK.md > Agent 配置 > 推断
```

---

## 工具权限控制

Skill 的 `allowed-tools` 可预批准工具调用：

```yaml
---
allowed-tools: read_file write_file browser_navigate
---
```

当 Skill 被注入时，这些工具调用无需用户确认。

---

## 最佳实践

### 1. Skill 设计原则

- **单一职责**: 每个 Skill 只做一件事
- **可复用**: 避免过于具体的 Skill
- **文档完整**: SKILL.md 应包含完整的工作流程

### 2. Skill 组织

```text
workspace/skills/
├── core/                  # 核心能力
│   ├── file-ops/
│   ├── reasoning/
│   └── communication/
├── domain/                # 领域特定
│   ├── web-testing/
│   ├── api-design/
│   └── data-analysis/
└── custom/                # 定制 Skill
```

### 3. Task Skill 管理

- 使用软链接引用全局 Skill
- 仅在必要时创建 Task 本地 Skill
- 保持 TASK.md Skills 清单简洁