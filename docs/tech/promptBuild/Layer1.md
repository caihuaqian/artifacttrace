# Layer1 - Identity + Tooling

## 📌 概述

Layer 1 是 Prompt 构建的**基础层**，定义 Agent 的身份和行为准则。它告诉智能体：
- **我是谁**（AGENTS.md）
- **我有什么能力**（TOOLS.md）

---

## 💡 核心逻辑

### 数据来源优先级

| 文件 | 加载顺序 | 说明 |
|------|----------|------|
| `agents/{agentId}/AGENTS.md` | 第 1 优先 | Agent 专属配置 |
| `task_root/AGENTS.md` | 第 2 优先 | 任务级覆盖 |
| `内置模板` | 兜底 | 默认行为规范 |

**原则**：Agent 目录配置 > Task 目录配置 > 内置默认值

---

## 📄 AGENTS.md 的作用

定义智能体的：
- 角色定位
- 基本原则
- 代码风格
- 错误处理策略

> ✅ **最佳实践**：控制内容在 5000 字符以内，确保 Token 效率

---

## 🛠️ TOOLS.md 的作用

描述工具的使用方式：
- 工具用途说明
- 参数清单（必填/可选）
- 使用场景建议
- 注意事项

> ✅ **最佳实践**：区分"工具能力"与"调用权限"——TOOL-first 架构中，能力由 Agent 绑定，权限由 SKILL 动态授权

---

## 🏗️ 输出结构

```markdown
# Agent Guidelines
[AGENTS.md 内容]

---

# Tool Usage Patterns
[TOOLS.md 内容]
```

---

## 📊 Token 占比

- **固定大小**：不随对话历史增长
- **占比**：5-10% 总 Token
- **稳定性**：同一 Agent 的所有 Run 共享相同 Layer 1

---

## 🔍 相关源码

| 功能 | 源码位置 |
|------|---------|
| 加载逻辑 | `crates/executor/src/runner/prompt/layers.rs` :: `load_agents()` / `load_tools()` |
| build_layer1() | `crates/executor/src/runner/prompt/layers.rs` :: `build_layer1()` |
| 默认模板常量 | `crates/executor/src/runner/prompt/layers.rs` :: `DEFAULT_AGENTS_TEMPLATE` / `DEFAULT_TOOLS_TEMPLATE` |

---

## ⚠️ 注意事项

1. **Agent 目录优先** —— 确保每个 Agent 有独立配置文件
2. **版本一致性** —— 所有 Run 使用相同的 Layer 1 内容
3. **内容精简** —— 避免冗余描述，保持高信息密度

---

## 🧭 与其他 Layer 的关系

Layer 1 是**全局身份层**，与 Layer 4（任务上下文）形成对比：

- **Layer 1**：回答"我是谁？我有什么能力？" → 全局、持久
- **Layer 4**：回答"这次要做什么？用什么策略？" → 任务级、动态
