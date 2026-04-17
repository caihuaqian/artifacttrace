# Layer7 - User Request

## 📌 概述

Layer 7 是 Prompt 的**最后一层**，包含用户的直接输入。它是 Agent 响应的**触发源**，告诉 Agent：
- **用户想要什么**（输入指令）
- **用户在做什么**（选中的代码/文件）

---

## 💡 核心逻辑

### 为什么独立为一层？

将用户请求放在最后，遵循了 LLM 的最佳实践：
- **就近原则**：最新的指令离输出最近，权重最高
- **明确意图**：清晰分离系统上下文与用户请求
- **便于调试**：快速定位是哪条指令触发了某个行为

---

## 🗂️ 数据组成

| 类别 | 内容 | 来源 |
|------|------|------|
| **Message** | 用户输入的文本 | 对话框 |
| **Selection** | 选中的代码片段 | 编辑器选中区域 |
| **Focused File** | 当前焦点文件 | Layer 5 已提供，此处可补充 |

---

## 🏗️ 输出结构

```markdown
# User Request

## Message
请分析这个代码文件，生成 API 文档。

## Context
- **Focused file**: `src/main.rs`
- **Selection**: lines 10-30 (以下代码片段)

```rust
fn main() {
    println!("Hello, world!");
}
```
```

---

## 🔄 特殊指令支持

Layer 7 还识别一些系统级命令：

| 指令 | 说明 |
|------|------|
| `!stop` | 停止当前 Run |
| `!continue` | 继续上一个 Run |
| `!retry` | 重试上一个操作 |
| `!compact` | 压缩历史 |

这些指令会在进入 LLM 前被拦截并执行对应逻辑。

---

## 📊 Token 占比

- **典型范围**：1-5% 总 Token
- **特点**：最小但最关键的一层
- **优化手段**：清理多余空白、限制选中代码长度

---

## 🔍 相关源码

| 功能 | 源码位置 |
|------|---------|
| build_layer7() | `crates/executor/src/runner/prompt/layers.rs` :: `build_layer7()` |
| InputContext 结构 | `crates/executor/src/runner/prompt/types.rs` :: `InputContext` / `SelectionContext` |
| 特殊指令处理 | `crates/executor/src/runner/prompt/utils.rs` :: `process_special_command()` |
| 前端传递逻辑 | `frontend/src/components/runs/SharedInputBox.tsx` :: `runsStart` 调用 |

---

## ⚠️ 注意事项

1. **输入清理** — 去除首尾空白，避免无效 Token
2. **选中内容截断** — 限制最大长度（默认 5,000 字符）
3. **语言推断** — 从文件扩展名自动推断代码高亮语言
4. **优先级最高** — Layer 7 的内容对模型决策影响最大

---

## 🧭 与其他 Layer 的关系

| Layer | 内容 | 作用 |
|-------|------|------|
| Layer 1-6 | 系统上下文 | 提供背景、规则、环境 |
| Layer 7 | 用户请求 | 触发具体响应 |

**本质**：Layer 7 是**意图入口**——它将用户的模糊需求（"帮我改改这里"）结合前面的所有上下文（文件内容、任务定义、历史摘要），转化为 Agent 可执行的精准行动。

---

## 📝 7-Layer 架构总结

完整的 Prompt 构建流程：

```text
Layer 1: Identity           → AGENTS.md + TOOLS.md      (我是谁)
Layer 2: History Summary    → 压缩的历史摘要            (过去发生了什么)
Layer 3: Recent Conversation → 最近几轮完整对话          (刚才做了什么)
Layer 4: Task Context       → SKILLS + TASK.md         (这次要做什么)
Layer 5: Environment        → UI 状态 + 工作目录        (在哪做)
Layer 6: Working Set        → 打开的文件内容           (正在编辑什么)
Layer 7: User Request       → 用户输入 + 选中代码      (现在想要什么)
```

**核心设计哲学**：从全局到局部、从历史到当前、从背景到意图——每一层都精确回答一个问题，组合起来形成完整的 Agent 决策上下文。
